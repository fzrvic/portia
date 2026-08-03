import React from 'react';
import { Download, RefreshCw, Database, CheckCircle2 } from 'lucide-react';

interface DatasetLoadingOverlayProps {
  isLoading: boolean;
  datasetName: string;
  loadingMessage?: string;
}

export const DatasetLoadingOverlay: React.FC<DatasetLoadingOverlayProps> = ({
  isLoading,
  datasetName,
  loadingMessage = 'DataLoader: Provisioning dataset into Data Repository...',
}) => {
  if (!isLoading) return null;

  return (
    <div className="fixed inset-0 z-50 bg-slate-900/40 backdrop-blur-xs flex items-center justify-center p-4 select-none animate-fade-in text-slate-900">
      <div className="bg-white border border-slate-300 rounded-2xl p-6 shadow-2xl max-w-md w-full text-center space-y-4">
        {/* Animated icon */}
        <div className="mx-auto w-14 h-14 rounded-2xl bg-gradient-to-tr from-cyan-600 to-blue-600 flex items-center justify-center shadow-md shadow-cyan-600/20 relative">
          <Database className="w-7 h-7 text-white" />
          <div className="absolute -bottom-1 -right-1 bg-white rounded-full p-1 border border-cyan-300">
            <RefreshCw className="w-3.5 h-3.5 text-cyan-600 animate-spin" />
          </div>
        </div>

        <div>
          <h3 className="text-base font-bold text-slate-900 mb-1">Loading Dataset</h3>
          <p className="text-sm font-semibold text-cyan-700">{datasetName}</p>
        </div>

        {/* Progress Card */}
        <div className="bg-slate-50 p-3.5 rounded-xl border border-slate-200 space-y-2">
          <div className="flex items-center justify-between text-xs text-slate-600 font-mono">
            <span>Status</span>
            <span className="text-cyan-700 font-semibold flex items-center gap-1">
              <Download className="w-3 h-3 animate-bounce" /> Loading
            </span>
          </div>

          <div className="w-full bg-slate-200 h-2 rounded-full overflow-hidden">
            <div className="bg-gradient-to-r from-cyan-600 to-blue-600 h-full w-full animate-pulse"></div>
          </div>

          <p className="text-xs text-slate-600 text-left pt-1 leading-relaxed">
            {loadingMessage}
          </p>
        </div>

        <div className="flex items-center justify-center gap-2 text-[11px] text-slate-500 font-mono">
          <CheckCircle2 className="w-3.5 h-3.5 text-emerald-600" />
          <span>Syncing Data Repository schema & indexes</span>
        </div>
      </div>
    </div>
  );
};
