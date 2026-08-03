import React from 'react';
import { X, Keyboard } from 'lucide-react';

interface ShortcutsModalProps {
  isOpen: boolean;
  onClose: () => void;
}

export const ShortcutsModal: React.FC<ShortcutsModalProps> = ({ isOpen, onClose }) => {
  if (!isOpen) return null;

  const shortcuts = [
    { key: 'Cmd / Ctrl + Enter', desc: 'Execute current SQL query (or selected text)' },
    { key: 'Alt + Shift + F', desc: 'Format SQL query code' },
    { key: 'Click Table Eye Icon', desc: 'Preview sample 20 rows of table' },
    { key: 'Click Table Code Icon', desc: 'Insert SELECT * FROM table LIMIT 30 into editor' },
  ];

  return (
    <div className="fixed inset-0 z-50 bg-slate-900/40 backdrop-blur-xs flex items-center justify-center p-4 select-none animate-fade-in text-slate-900">
      <div className="bg-white border border-slate-300 rounded-xl shadow-2xl w-full max-w-md overflow-hidden">
        <div className="px-4 py-3 border-b border-slate-200 bg-slate-50 flex items-center justify-between">
          <div className="flex items-center gap-2">
            <Keyboard className="w-4 h-4 text-cyan-600" />
            <h2 className="text-sm font-bold text-slate-900 m-0">Keyboard Shortcuts & Help</h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="p-1 text-slate-400 hover:text-slate-700 rounded hover:bg-slate-100 transition cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="p-4 space-y-2">
          {shortcuts.map((sc, i) => (
            <div
              key={i}
              className="flex items-center justify-between p-2.5 rounded-lg bg-slate-50 border border-slate-200 text-xs"
            >
              <span className="text-slate-700">{sc.desc}</span>
              <kbd className="px-2 py-1 bg-white border border-slate-300 text-cyan-700 font-mono text-[11px] rounded shadow-xs font-semibold">
                {sc.key}
              </kbd>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
};
