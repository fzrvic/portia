import { StrictMode, Suspense, lazy } from 'react'
import { createRoot } from 'react-dom/client'
import './index.css'
import App from './App.tsx'
const DesktopWorkbench = lazy(() => import('./desktop/DesktopWorkbench.tsx'));

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    {window.__TAURI__ ? <Suspense fallback={<p>Opening local workspaces…</p>}><DesktopWorkbench /></Suspense> : <App />}
  </StrictMode>,
)
