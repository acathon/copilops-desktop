// Unified diff with added / removed / hunk lines told apart by colour and by the
// leading sign (never by colour alone).
import styles from './DiffView.module.css';

function kindOf(line: string): 'add' | 'del' | 'hunk' | 'meta' | 'ctx' {
  if (line.startsWith('+++') || line.startsWith('---') || line.startsWith('diff ') || line.startsWith('index ')) return 'meta';
  if (line.startsWith('@@')) return 'hunk';
  if (line.startsWith('+')) return 'add';
  if (line.startsWith('-')) return 'del';
  return 'ctx';
}

export function DiffView({ diff, maxHeight }: { diff: string; maxHeight?: number }) {
  const lines = diff.replace(/\n$/, '').split('\n');
  return (
    <pre className={styles.diff} data-max={maxHeight ? 'true' : undefined} data-testid="diff-view">
      <code>
        {lines.map((line, index) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: diff lines are static and ordered.
          <span key={index} className={styles.line} data-kind={kindOf(line)}>
            {line || ' '}
          </span>
        ))}
      </code>
    </pre>
  );
}
