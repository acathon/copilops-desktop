// Splits a byte stream into newline-delimited messages with a hard size limit.

export class LineSplitter {
  private buffered: Buffer[] = [];
  private bufferedBytes = 0;

  constructor(private readonly maxLineBytes: number) {}

  /**
   * Feeds a chunk and returns the complete lines it finished. Throws when a
   * single line exceeds the limit (a protocol violation by the peer).
   */
  push(chunk: Buffer): string[] {
    const lines: string[] = [];
    let start = 0;
    for (;;) {
      const newline = chunk.indexOf(0x0a, start);
      if (newline === -1) break;
      const piece = chunk.subarray(start, newline);
      this.append(piece);
      lines.push(this.take());
      start = newline + 1;
    }
    if (start < chunk.length) this.append(chunk.subarray(start));
    return lines;
  }

  private append(piece: Buffer): void {
    this.bufferedBytes += piece.length;
    if (this.bufferedBytes > this.maxLineBytes) {
      this.buffered = [];
      this.bufferedBytes = 0;
      throw new Error(`line exceeds ${this.maxLineBytes} bytes`);
    }
    if (piece.length > 0) this.buffered.push(Buffer.from(piece));
  }

  private take(): string {
    const line = Buffer.concat(this.buffered).toString('utf8').replace(/\r$/, '');
    this.buffered = [];
    this.bufferedBytes = 0;
    return line;
  }
}
