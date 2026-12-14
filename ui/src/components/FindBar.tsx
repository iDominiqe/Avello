import React, { useEffect, useRef } from 'react';
import { ChevronUp, ChevronDown, Search, X } from 'lucide-react';

interface FindBarProps {
  open: boolean;
  query: string;
  activeMatch: number;
  totalMatches: number;
  onQueryChange: (query: string) => void;
  onNext: () => void;
  onPrev: () => void;
  onClose: () => void;
}

export const FindBar: React.FC<FindBarProps> = ({
  open,
  query,
  activeMatch,
  totalMatches,
  onQueryChange,
  onNext,
  onPrev,
  onClose,
}) => {
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (open) {
      requestAnimationFrame(() => {
        inputRef.current?.focus();
        inputRef.current?.select();
      });
    }
  }, [open]);

  if (!open) return null;

  return (
    <div className="find-bar" role="search" aria-label="Поиск на странице">
      <div className="find-bar-pill">
        <Search className="w-3.5 h-3.5 text-muted" />
        <input
          ref={inputRef}
          type="text"
          className="find-bar-input"
          value={query}
          onChange={e => onQueryChange(e.target.value)}
          onKeyDown={e => {
            if (e.key === 'Escape') {
              e.preventDefault();
              onClose();
            } else if (e.key === 'Enter') {
              e.preventDefault();
              if (e.shiftKey) onPrev();
              else onNext();
            }
          }}
          placeholder="Найти на странице..."
        />
        <span className="find-bar-count">
          {query.trim() ? `${activeMatch} / ${totalMatches}` : ''}
        </span>
        <button
          type="button"
          className="find-bar-btn"
          onClick={onPrev}
          disabled={!query.trim() || totalMatches === 0}
          title="Предыдущее совпадение (Shift+Enter)"
        >
          <ChevronUp className="w-4 h-4" />
        </button>
        <button
          type="button"
          className="find-bar-btn"
          onClick={onNext}
          disabled={!query.trim() || totalMatches === 0}
          title="Следующее совпадение (Enter)"
        >
          <ChevronDown className="w-4 h-4" />
        </button>
        <button
          type="button"
          className="find-bar-btn"
          onClick={onClose}
          title="Закрыть поиск (Esc)"
        >
          <X className="w-4 h-4" />
        </button>
      </div>
    </div>
  );
};

export default FindBar;
