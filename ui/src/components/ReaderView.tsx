import React, { useMemo, useState } from 'react';
import { BookOpen, X, Minus, Plus, ExternalLink } from 'lucide-react';
import clsx from 'clsx';
import { ReaderArticle } from '../types/browser';

interface ReaderViewProps {
  article: ReaderArticle;
  onClose: () => void;
}

const ALLOWED_TAGS = new Set([
  'P', 'H1', 'H2', 'H3', 'H4', 'H5', 'H6', 'UL', 'OL', 'LI',
  'BLOCKQUOTE', 'PRE', 'CODE', 'A', 'STRONG', 'EM', 'B', 'I',
  'BR', 'HR', 'FIGURE', 'FIGCAPTION', 'IMG', 'DIV', 'SECTION', 'SPAN',
]);

function sanitizeArticleHtml(rawHtml: string): string {
  try {
    const doc = new DOMParser().parseFromString(rawHtml, 'text/html');
    const cleanNode = (el: Element) => {
      for (const child of Array.from(el.children)) {
        cleanNode(child);
        if (!ALLOWED_TAGS.has(child.tagName)) {
          child.remove();
          continue;
        }
        for (const attr of Array.from(child.attributes)) {
          const name = attr.name.toLowerCase();
          const val = (attr.value || '').trim().toLowerCase();
          const allowed =
            (child.tagName === 'A' && name === 'href') ||
            (child.tagName === 'IMG' && (name === 'src' || name === 'alt'));
          if (!allowed || val.startsWith('javascript:') || val.startsWith('data:text/html')) {
            child.removeAttribute(attr.name);
          }
        }
        if (child.tagName === 'A') {
          child.setAttribute('rel', 'noopener noreferrer');
          child.setAttribute('target', '_blank');
        }
      }
    };
    cleanNode(doc.body);
    return doc.body.innerHTML;
  } catch {
    return '';
  }
}

export const ReaderView: React.FC<ReaderViewProps> = ({ article, onClose }) => {
  const [paperTheme, setPaperTheme] = useState<'dark' | 'sepia' | 'light'>('dark');
  const [fontSize, setFontSize] = useState(18);

  const sanitizedHtml = useMemo(() => sanitizeArticleHtml(article.contentHtml), [article.contentHtml]);
  const readMins = Math.max(1, Math.round((article.textLength || 400) / 1000));

  return (
    <div className={clsx('reader-view-overlay', `reader-theme-${paperTheme}`)}>
      <div className="reader-toolbar">
        <div className="reader-toolbar-meta">
          <BookOpen className="w-4 h-4 text-accent" />
          <span>Режим чтения</span>
          {article.siteName && <span className="reader-site-badge">{article.siteName}</span>}
          <span className="reader-read-time">~{readMins} мин</span>
        </div>

        <div className="reader-toolbar-controls">
          <div className="reader-size-group">
            <button
              type="button"
              className="reader-ctrl-btn"
              onClick={() => setFontSize(s => Math.max(14, s - 2))}
              title="Уменьшить шрифт"
            >
              <Minus className="w-3.5 h-3.5" />
            </button>
            <span className="reader-size-label">{fontSize}px</span>
            <button
              type="button"
              className="reader-ctrl-btn"
              onClick={() => setFontSize(s => Math.min(26, s + 2))}
              title="Увеличить шрифт"
            >
              <Plus className="w-3.5 h-3.5" />
            </button>
          </div>

          <div className="reader-paper-group">
            {(['dark', 'sepia', 'light'] as const).map(mode => (
              <button
                key={mode}
                type="button"
                className={clsx('reader-paper-dot', `dot-${mode}`, paperTheme === mode && 'active')}
                onClick={() => setPaperTheme(mode)}
                title={mode === 'dark' ? 'Тёмная бумага' : mode === 'sepia' ? 'Сепия' : 'Светлая бумага'}
              />
            ))}
          </div>

          <button
            type="button"
            className="reader-close-btn"
            onClick={onClose}
            title="Выйти из режима чтения (Alt+R)"
          >
            <X className="w-4 h-4" />
            <span>Закрыть</span>
          </button>
        </div>
      </div>

      <article className="reader-article-scroll">
        <div className="reader-article-container" style={{ fontSize: `${fontSize}px` }}>
          <header className="reader-article-header">
            <h1 className="reader-article-title">{article.title}</h1>
            <div className="reader-article-sub">
              {article.byline && <span>{article.byline}</span>}
              <a
                href={article.url}
                target="_blank"
                rel="noopener noreferrer"
                className="reader-source-link"
              >
                <ExternalLink className="w-3.5 h-3.5" />
                <span>Оригинал</span>
              </a>
            </div>
          </header>
          <div
            className="reader-article-body"
            dangerouslySetInnerHTML={{ __html: sanitizedHtml }}
          />
        </div>
      </article>
    </div>
  );
};

export default ReaderView;
