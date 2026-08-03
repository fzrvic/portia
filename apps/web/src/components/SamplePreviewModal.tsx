import React from 'react';
import { X, Table, Code2, RefreshCw } from 'lucide-react';
import type { QueryResult } from '../services/api';

interface SamplePreviewModalProps {
  tableName: string | null;
  sampleData: QueryResult | null;
  isLoading: boolean;
  onClose: () => void;
  onInsertQuery: (query: string) => void;
}

export const SamplePreviewModal: React.FC<SamplePreviewModalProps> = ({
  tableName,
  sampleData,
  isLoading,
  onClose,
  onInsertQuery,
}) => {
  if (!tableName) return null;

  return (
    <div className="fixed inset-0 z-50 bg-black/60 backdrop-blur-sm flex items-center justify-center p-4 select-none animate-fade-in">
      <div className="bg-slate-900 border border-slate-700/80 rounded-xl shadow-2xl w-full max-w-4xl max-h-[85vh] flex flex-col overflow-hidden">
        {/* Header */}
        <div className="px-4 py-3 border-b border-slate-800 bg-slate-950/80 flex items-center justify-between">
          <div className="flex items-center gap-2">
            <div className="p-1.5 bg-cyan-500/10 text-cyan-400 rounded-lg">
              <Table className="w-4 h-4" />
            </div>
            <div>
              <h2 className="text-sm font-bold text-slate-100 m-0">
                Table Preview: <span className="text-cyan-400 font-mono">{tableName}</span>
              </h2>
              <p className="text-[11px] text-slate-400 m-0">Showing sample 20 rows of dataset table</p>
            </div>
          </div>

          <div className="flex items-center gap-2">
            <button
              onClick={() => {
                onInsertQuery(`SELECT * FROM "${tableName}" LIMIT 30;`);
                onClose();
              }}
              className="px-3 py-1.5 bg-emerald-600 hover:bg-emerald-500 text-white rounded-lg text-xs font-semibold flex items-center gap-1.5 transition cursor-pointer"
            >
              <Code2 className="w-3.5 h-3.5" />
              <span>Insert SQL Code</span>
            </button>
            <button
              onClick={onClose}
              className="p-1.5 text-slate-400 hover:text-white rounded-lg hover:bg-slate-800 transition cursor-pointer"
            >
              <X className="w-4 h-4" />
            </button>
          </div>
        </div>

        {/* Content Table */}
        <div className="flex-1 overflow-auto p-4 bg-slate-950">
          {isLoading ? (
            <div className="flex flex-col items-center justify-center h-48 text-slate-400 text-xs gap-2">
              <RefreshCw className="w-5 h-5 text-cyan-400 animate-spin" />
              <span>Fetching sample data from the remote environment...</span>
            </div>
          ) : !sampleData || sampleData.rows.length === 0 ? (
            <div className="text-center p-8 text-slate-500 text-xs">
              No sample rows found in table <span className="font-mono">{tableName}</span>.
            </div>
          ) : (
            <table className="w-full text-left text-xs font-mono border-collapse">
              <thead className="sticky top-0 bg-slate-900 text-slate-300 border-b border-slate-800">
                <tr>
                  <th className="w-10 px-3 py-2 text-center text-slate-500 border-r border-slate-800">
                    #
                  </th>
                  {sampleData.columns.map((col) => (
                    <th
                      key={col}
                      className="px-3 py-2 font-semibold text-slate-200 border-r border-slate-800"
                    >
                      {col}
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {sampleData.rows.map((row, idx) => (
                  <tr
                    key={idx}
                    className="border-b border-slate-800/60 hover:bg-slate-800/40 transition"
                  >
                    <td className="px-3 py-1.5 text-center text-slate-500 border-r border-slate-800/60 font-sans">
                      {idx + 1}
                    </td>
                    {sampleData.columns.map((col) => {
                      const val = row[col];
                      const isNull = val === null || val === undefined;
                      return (
                        <td
                          key={col}
                          className="px-3 py-1.5 border-r border-slate-800/60 text-slate-200 max-w-xs truncate"
                        >
                          {isNull ? (
                            <span className="text-slate-600 italic">NULL</span>
                          ) : (
                            String(val)
                          )}
                        </td>
                      );
                    })}
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
      </div>
    </div>
  );
};
