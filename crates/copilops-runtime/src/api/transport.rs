//! NDJSON framing with a hard size limit. A line longer than the limit is
//! discarded up to its newline and reported as `TooLarge`, so a hostile or
//! buggy client cannot make the runtime buffer unbounded input.

use tokio::io::{AsyncBufRead, AsyncBufReadExt};

#[derive(Debug, PartialEq, Eq)]
pub enum Frame {
    Line(Vec<u8>),
    TooLarge,
    Eof,
}

pub async fn read_frame<R>(reader: &mut R, max: usize) -> std::io::Result<Frame>
where
    R: AsyncBufRead + Unpin,
{
    let mut buf = Vec::new();
    let mut overflow = false;
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            return Ok(if overflow {
                Frame::TooLarge
            } else if buf.is_empty() {
                Frame::Eof
            } else {
                Frame::Line(trim_cr(buf))
            });
        }
        let (take, done) = match available.iter().position(|&b| b == b'\n') {
            Some(i) => (i + 1, true),
            None => (available.len(), false),
        };
        if !overflow {
            let end = if done { take - 1 } else { take };
            if buf.len() + end > max {
                overflow = true;
                buf = Vec::new();
            } else {
                buf.extend_from_slice(&available[..end]);
            }
        }
        reader.consume(take);
        if done {
            return Ok(if overflow {
                Frame::TooLarge
            } else {
                Frame::Line(trim_cr(buf))
            });
        }
    }
}

fn trim_cr(mut line: Vec<u8>) -> Vec<u8> {
    if line.last() == Some(&b'\r') {
        line.pop();
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::BufReader;

    async fn frames(input: &[u8], max: usize) -> Vec<Frame> {
        let mut reader = BufReader::with_capacity(4, input);
        let mut out = Vec::new();
        loop {
            let f = read_frame(&mut reader, max).await.unwrap();
            let eof = f == Frame::Eof;
            out.push(f);
            if eof {
                return out;
            }
        }
    }

    #[tokio::test]
    async fn splits_lines_and_strips_cr() {
        let f = frames(b"{\"a\":1}\r\n{\"b\":2}\n", 64).await;
        assert_eq!(
            f,
            vec![
                Frame::Line(b"{\"a\":1}".to_vec()),
                Frame::Line(b"{\"b\":2}".to_vec()),
                Frame::Eof
            ]
        );
    }

    #[tokio::test]
    async fn oversized_line_is_skipped_and_reading_continues() {
        let f = frames(b"0123456789abcdef\nok\n", 8).await;
        assert_eq!(
            f,
            vec![Frame::TooLarge, Frame::Line(b"ok".to_vec()), Frame::Eof]
        );
    }

    #[tokio::test]
    async fn trailing_line_without_newline_is_returned() {
        let f = frames(b"last", 8).await;
        assert_eq!(f, vec![Frame::Line(b"last".to_vec()), Frame::Eof]);
    }
}
