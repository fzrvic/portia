import React, { useRef, useEffect } from 'react';
import Editor from '@monaco-editor/react';
import type { OnMount } from '@monaco-editor/react';
import { Play, Sparkles, Trash2, Code } from 'lucide-react';
import { format } from 'sql-formatter';
import type { TableSchema } from '../services/duckdb';

interface SqlEditorProps {
  value: string;
  onChange: (val: string) => void;
  onExecute: (queryToRun: string) => void;
  schemas: TableSchema[];
  theme: 'dark' | 'light';
}

export const SqlEditor: React.FC<SqlEditorProps> = ({
  value,
  onChange,
  onExecute,
  schemas,
  theme,
}) => {
  const editorRef = useRef<any>(null);
  const monacoRef = useRef<any>(null);

  // Setup Monaco completion provider for SQL tables & columns
  useEffect(() => {
    if (!monacoRef.current) return;
    const monaco = monacoRef.current;

    const provider = monaco.languages.registerCompletionItemProvider('sql', {
      provideCompletionItems: (model: any, position: any) => {
        const word = model.getWordUntilPosition(position);
        const range = {
          startLineNumber: position.lineNumber,
          endLineNumber: position.lineNumber,
          startColumn: word.startColumn,
          endColumn: word.endColumn,
        };

        const suggestions: any[] = [];

        // Add table suggestions
        schemas.forEach((table) => {
          suggestions.push({
            label: table.name,
            kind: monaco.languages.CompletionItemKind.Class,
            insertText: table.name,
            detail: `Table (${table.rowCount} rows)`,
            range: range,
          });

          // Add column suggestions
          table.columns.forEach((col) => {
            suggestions.push({
              label: `${col.name}`,
              kind: monaco.languages.CompletionItemKind.Field,
              insertText: col.name,
              detail: `Column (${col.type}) in ${table.name}`,
              range: range,
            });
          });
        });

        // Add common SQL keywords
        const keywords = [
          'SELECT', 'FROM', 'WHERE', 'JOIN', 'LEFT JOIN', 'RIGHT JOIN',
          'INNER JOIN', 'ON', 'GROUP BY', 'HAVING', 'ORDER BY', 'LIMIT',
          'ASC', 'DESC', 'COUNT', 'SUM', 'AVG', 'MIN', 'MAX', 'CREATE TABLE',
          'INSERT INTO', 'UPDATE', 'DELETE', 'WITH', 'AS', 'OVER', 'PARTITION BY'
        ];

        keywords.forEach((kw) => {
          suggestions.push({
            label: kw,
            kind: monaco.languages.CompletionItemKind.Keyword,
            insertText: kw,
            range: range,
          });
        });

        return { suggestions };
      },
    });

    return () => {
      provider.dispose();
    };
  }, [schemas]);

  const handleEditorDidMount: OnMount = (editor, monaco) => {
    editorRef.current = editor;
    monacoRef.current = monaco;

    // Add Ctrl+Enter or Cmd+Enter keybinding to execute query
    editor.addCommand(monaco.KeyMod.CtrlCmd | monaco.KeyCode.Enter, () => {
      triggerExecution(editor);
    });
  };

  const triggerExecution = (editor: any) => {
    const selection = editor.getSelection();
    const selectedText = editor.getModel().getValueInRange(selection);
    const queryToRun = selectedText.trim() ? selectedText : editor.getValue();
    if (queryToRun.trim()) {
      onExecute(queryToRun);
    }
  };

  const handleRunClick = () => {
    if (editorRef.current) {
      triggerExecution(editorRef.current);
    } else {
      onExecute(value);
    }
  };

  const handleFormatClick = () => {
    try {
      const formatted = format(value, { language: 'sqlite' });
      onChange(formatted);
    } catch (err) {
      console.warn('SQL formatting warning:', err);
    }
  };

  const handleClearClick = () => {
    onChange('');
  };

  return (
    <div className="flex-1 flex flex-col h-full bg-slate-900 overflow-hidden">
      {/* Editor Action Toolbar */}
      <div className="h-10 border-b border-slate-800 bg-slate-950/70 px-3 flex items-center justify-between shrink-0 select-none">
        <div className="flex items-center gap-2 text-xs font-semibold text-slate-300">
          <Code className="w-4 h-4 text-cyan-400" />
          <span>SQL Query Editor</span>
          <span className="text-[10px] text-slate-500 font-mono hidden sm:inline">
            (Press Cmd/Ctrl + Enter to run)
          </span>
        </div>

        <div className="flex items-center gap-2">
          <button
            onClick={handleFormatClick}
            className="px-2.5 py-1 bg-slate-800 hover:bg-slate-700 text-slate-300 hover:text-white rounded border border-slate-700 transition flex items-center gap-1.5 text-xs cursor-pointer"
            title="Format SQL Code (Alt+Shift+F)"
          >
            <Sparkles className="w-3.5 h-3.5 text-amber-400" />
            <span>Format</span>
          </button>

          <button
            onClick={handleClearClick}
            className="px-2.5 py-1 bg-slate-800 hover:bg-slate-700 text-slate-300 hover:text-rose-300 rounded border border-slate-700 transition flex items-center gap-1.5 text-xs cursor-pointer"
            title="Clear editor"
          >
            <Trash2 className="w-3.5 h-3.5" />
            <span>Clear</span>
          </button>

          <button
            onClick={handleRunClick}
            className="px-3.5 py-1 bg-gradient-to-r from-emerald-600 to-teal-600 hover:from-emerald-500 hover:to-teal-500 text-white rounded font-semibold transition flex items-center gap-1.5 text-xs shadow-md shadow-emerald-900/30 cursor-pointer"
          >
            <Play className="w-3.5 h-3.5 fill-current" />
            <span>Run Query</span>
          </button>
        </div>
      </div>

      {/* Monaco Code Editor */}
      <div className="flex-1 w-full relative">
        <Editor
          height="100%"
          language="sql"
          theme={theme === 'dark' ? 'vs-dark' : 'light'}
          value={value}
          onChange={(val) => onChange(val || '')}
          onMount={handleEditorDidMount}
          options={{
            minimap: { enabled: false },
            fontSize: 13,
            lineNumbers: 'on',
            scrollBeyondLastLine: false,
            automaticLayout: true,
            tabSize: 2,
            fontFamily: 'Consolas, Monaco, "Courier New", monospace',
            wordWrap: 'on',
            padding: { top: 10, bottom: 10 },
          }}
        />
      </div>
    </div>
  );
};
