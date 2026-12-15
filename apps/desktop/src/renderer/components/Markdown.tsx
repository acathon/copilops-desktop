// Renders untrusted model output as Markdown (docs/ELECTRON_SECURITY.md §9):
// raw HTML is skipped, images become plain links (the CSP blocks remote images
// anyway), and links open through the shell's confirmed external-link flow.
import { isValidElement, type ReactElement, type ReactNode, useEffect, useState } from 'react';
import ReactMarkdown, { type Components } from 'react-markdown';
import remarkGfm from 'remark-gfm';
import { CheckIcon, CopyIcon } from './icons';
import styles from './Markdown.module.css';

export function CopyButton({ text, label }: { text: string; label: string }) {
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    if (!copied) return;
    const timer = setTimeout(() => setCopied(false), 1500);
    return () => clearTimeout(timer);
  }, [copied]);
  return (
    <button
      type="button"
      className={styles.copy}
      aria-label={copied ? 'Copied' : label}
      onClick={() => {
        void navigator.clipboard.writeText(text).then(() => setCopied(true));
      }}
    >
      {copied ? <CheckIcon /> : <CopyIcon />}
      <span aria-hidden="true">{copied ? 'Copied' : 'Copy'}</span>
    </button>
  );
}

function textOf(node: ReactNode): string {
  if (typeof node === 'string' || typeof node === 'number') return String(node);
  if (Array.isArray(node)) return node.map(textOf).join('');
  if (isValidElement(node)) return textOf((node as ReactElement<{ children?: ReactNode }>).props.children);
  return '';
}

const components: Components = {
  a: ({ node: _node, href, children }) => (
    <a href={href} target="_blank" rel="noreferrer noopener">
      {children}
    </a>
  ),
  img: ({ node: _node, src, alt }) => (
    <a href={typeof src === 'string' ? src : undefined} target="_blank" rel="noreferrer noopener">
      {alt || 'Image'}
    </a>
  ),
  pre: ({ node: _node, children }) => {
    const code = isValidElement(children) ? (children as ReactElement<{ className?: string; children?: ReactNode }>) : null;
    const language = /language-([\w+-]+)/.exec(code?.props.className ?? '')?.[1] ?? 'text';
    const text = textOf(code?.props.children ?? children).replace(/\n$/, '');
    return (
      <div className={styles.codeBlock}>
        <div className={styles.codeHeader}>
          <span>{language}</span>
          <CopyButton text={text} label={`Copy ${language} code`} />
        </div>
        <pre>
          <code>{text}</code>
        </pre>
      </div>
    );
  },
};

export function Markdown({ text }: { text: string }) {
  return (
    <div className={styles.markdown}>
      <ReactMarkdown remarkPlugins={[remarkGfm]} components={components} skipHtml>
        {text}
      </ReactMarkdown>
    </div>
  );
}
