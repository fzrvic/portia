# Implementation Plan: Google Drive Raw Asset Ingestion

This document details the design and execution plan to add a new feature for importing raw data files directly from Google Drive into the LearnSQL Data Repository.

## Goal Description
Integrate Google Drive file downloads into the Data Repository import pipeline. Users will browse and select files (CSV, Parquet, JSONL, SQLite, ZIP) from their Google Drive via the client-side Google Picker API. The backend API will submit a durable Temporal workflow that uses a stored Google OAuth Client ID, Secret, and Refresh Token to authorize, retrieve, unpack, and upload the file to S3 storage as a Raw Asset.

## User Review Required

> [!IMPORTANT]
> **Authentication Setup**: The integration requires backend credentials and frontend client keys configured on Google Cloud Console.
> - **Backend (`.env`)**:
>   - `GOOGLE_CLIENT_ID`: OAuth Client ID.
>   - `GOOGLE_CLIENT_SECRET`: OAuth Client Secret.
>   - `GOOGLE_REFRESH_TOKEN`: Permanent offline refresh token to obtain fresh access tokens during background downloads.
> - **Frontend (Vite env vars)**:
>   - `VITE_GOOGLE_CLIENT_ID`: Client ID for client-side authentication.
>   - `VITE_GOOGLE_DEVELOPER_KEY`: API Key (Developer Key) with Google Picker API enabled.
>   - `VITE_GOOGLE_APP_ID`: Project Number (App ID) required to instantiate the Picker.

### Google Cloud Console Setup Steps
1. **Create a Google Cloud Project**:
   - Go to the [Google Cloud Console](https://console.cloud.google.com/).
   - Click "Select a project" -> "New Project". Give it a name and click "Create".
   - Note the **Project Number** (this is your `VITE_GOOGLE_APP_ID`).
2. **Enable Google APIs**:
   - Navigate to **APIs & Services** > **Library**.
   - Search for **Google Drive API** and click **Enable**.
   - Search for **Google Picker API** and click **Enable**.
3. **Configure OAuth Consent Screen**:
   - Navigate to **APIs & Services** > **OAuth consent screen**.
   - Choose User Type: **External** and click "Create".
   - Fill in App Information (App name, support email, developer email).
   - In **Scopes**, click "Add or remove scopes", add `.../auth/drive.readonly` (Google Drive API Read-Only scope), and click "Save and continue".
   - In **Test Users**, add the Google email address(es) that you will use to sign in and test. Click "Save and continue".
4. **Generate Credentials**:
   - Navigate to **APIs & Services** > **Credentials**.
   - **Create API Key**:
     - Click **+ Create Credentials** > **API Key**. Copy the key. (This is `VITE_GOOGLE_DEVELOPER_KEY`).
   - **Create OAuth Client ID**:
     - Click **+ Create Credentials** > **OAuth client ID**.
     - Application Type: **Web application**.
     - Under **Authorized JavaScript origins**, add: `http://localhost:5173` (Frontend Vite URL).
     - Under **Authorized redirect URIs**, add:
       - `http://localhost:5173`
       - `https://developers.google.com/oauthplayground` (Temporarily needed to generate the refresh token).
     - Click "Create". Copy the **Client ID** (used as `GOOGLE_CLIENT_ID` and `VITE_GOOGLE_CLIENT_ID`) and **Client Secret** (used as `GOOGLE_CLIENT_SECRET`).
5. **Generate the Backend Refresh Token**:
   - Go to the [Google OAuth 2.0 Playground](https://developers.google.com/oauthplayground/).
   - Click the **Gear icon (OAuth 2.0 Configuration)** in the top right:
     - Check **Use your own OAuth credentials**.
     - Enter your **OAuth Client ID** and **OAuth Client Secret**.
     - Close the settings panel.
   - Under **Step 1 (Select & authorize APIs)**, input the scope: `https://www.googleapis.com/auth/drive.readonly` and click **Authorize APIs**.
   - Sign in with your test Google Account and approve permissions.
   - Under **Step 2 (Exchange authorization code for tokens)**, click **Exchange authorization code for tokens**.
   - Copy the generated **Refresh Token** (this is `GOOGLE_REFRESH_TOKEN`).

---

## Proposed Changes

### Database Layer
A new database migration file is required to track Google Drive background import jobs.

#### [NEW] `apps/api/migrations/0015_google_drive_dataset_imports.sql`
Creates the `google_drive_import_jobs` table to persist job states (QUEUED, RUNNING, COMPLETED, FAILED), metadata, progress metrics, and errors.
```sql
CREATE TABLE IF NOT EXISTS google_drive_import_jobs (
  id UUID PRIMARY KEY,
  workspace_id UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  raw_asset_id UUID REFERENCES raw_assets(id) ON DELETE SET NULL,
  status VARCHAR(20) NOT NULL DEFAULT 'QUEUED',
  file_id TEXT NOT NULL,
  file_name TEXT NOT NULL,
  display_name VARCHAR(255) NOT NULL,
  description TEXT,
  source_metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
  bytes_downloaded BIGINT NOT NULL DEFAULT 0,
  max_bytes BIGINT NOT NULL,
  error_message TEXT,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  started_at TIMESTAMPTZ,
  completed_at TIMESTAMPTZ
);

CREATE INDEX IF NOT EXISTS idx_google_drive_import_jobs_workspace_created
  ON google_drive_import_jobs(workspace_id, created_at DESC);
```

---

### Backend Service Layer (`apps/api`)

#### [NEW] `apps/api/src/services/google_drive.rs`
Implements the core Google Drive import management, client, and token refresh:
- `GoogleDriveImportManager`: Handles job creation, starting jobs, querying, and execution.
- `GoogleDriveClient`: Encapsulates OAuth token retrieval and Drive API endpoints:
  - Fetches file metadata from `GET https://www.googleapis.com/drive/v3/files/{fileId}`.
  - Downloads binary files from `GET https://www.googleapis.com/drive/v3/files/{fileId}?alt=media` using range streams to enforce size limits (like Kaggle downloads).
- `execute_import`: Public service entrypoint invoked from Temporal activities.

#### [NEW] `apps/api/src/repositories/google_drive_job.rs`
Declares the `GoogleDriveJobRepository` trait and the concrete `PostgresGoogleDriveJobRepository` to manage database operations on `google_drive_import_jobs` (CRUD, status transitions, progress telemetry).

#### [MODIFY] `apps/api/src/repositories/mod.rs` & `models.rs`
- Export `google_drive_job` repository and registers `GoogleDriveImportJob` struct.

#### [NEW] `apps/api/src/workflows/google_drive_import.rs`
Defines the `GoogleDriveImportWorkflow` and `GoogleDriveImportInput`/`Output` types for Temporal.
```rust
#[workflow]
#[derive(Default)]
pub struct GoogleDriveImportWorkflow;

#[workflow_methods]
impl GoogleDriveImportWorkflow {
    #[run]
    pub async fn run(ctx: &mut WorkflowContext<Self>, input: GoogleDriveImportInput) -> WorkflowResult<GoogleDriveImportOutput> {
        Ok(ctx.start_activity(
            JobActivities::run_google_drive_import,
            input.job_id,
            job_activity_options(15, 3),
        ).await?)
    }
}
```

#### [MODIFY] `apps/api/src/workflows/activities.rs`
Add activity function `run_google_drive_import(self: Arc<Self>, ctx: ActivityContext, job_id: Uuid) -> Result<GoogleDriveImportOutput, ActivityError>` to fetch the job, execute the Google Drive file download, extract it, compile/upload the raw assets to S3, and mark it as completed in the database.

#### [MODIFY] `apps/api/src/workflows/mod.rs`
Export `google_drive_import` workflow and input modules.

#### [MODIFY] `apps/api/src/bin/worker.rs`
Register the new `GoogleDriveImportWorkflow` in the Temporal worker configuration.

#### [MODIFY] `apps/api/src/services/temporal_client.rs`
Implement `start_google_drive_import` wrapper to initiate the workflow from API routes.

#### [MODIFY] `apps/api/src/lib.rs` & `main.rs`
Inject and register `google_drive_job` repository and the `GoogleDriveImportManager` into `AppState`.

---

### Backend API Routes Layer

#### [MODIFY] `apps/api/src/routes/raw.rs`
Add the following HTTP routes for managing Google Drive import jobs:
- `POST /api/workspaces/:id/raw/google-drive/import-jobs`: Spawns a new import job.
- `GET /api/workspaces/:id/raw/google-drive/import-jobs/:job_id`: Fetches the status/progress of a job.

---

### Frontend UI Layer (`apps/web`)

#### [NEW] `apps/web/src/components/GoogleDriveImportPanel.tsx`
Provides the UI panel for Google Drive file ingestion:
- Dynamically loads Google Identity Services (`gsi`) and Google Client Library (`gapi`).
- Prompts client OAuth login using `google.accounts.oauth2.initTokenClient` to request access to the `https://www.googleapis.com/auth/drive.readonly` scope.
- Configures and displays the `google.picker.Picker` to let users search and select their files.
- Submits selected files to the backend for background download and displays a polling progress bar (similar to the Kaggle UI).

#### [MODIFY] `apps/web/src/components/DataRepositoryPage.tsx`
Add a tab for "Google Drive Ingestion" that shows the `GoogleDriveImportPanel` and a table listing previous/current Google Drive import jobs.

#### [MODIFY] `apps/web/src/services/api.ts`
Implement TypeScript bindings and API client calls for the new Google Drive endpoints.

---

## Verification Plan

### Automated Tests
1. **Unit Tests**:
   - Write unit tests in `apps/api/src/services/google_drive.rs` to verify that `validate_file_id` (Google File ID syntax validation) behaves correctly.
   - Run `DUCKDB_DOWNLOAD_LIB=1 cargo test` to confirm everything builds and passes.

2. **Integration Verification**:
   - Add integration test steps in a new script or mock endpoint to verify that the Google Drive oauth client correctly handles range streams and extracts downloaded files.

### Manual Verification
1. Clean volumes and restart Docker Compose stack:
   ```bash
   docker compose down -v
   docker compose up --build -d
   ```
2. Navigate to `http://localhost:5173` and click "Data Repository".
3. Open the "Google Drive Ingestion" panel, sign in with a test Google Account, and select a file (e.g., a `.csv` or `.sqlite` file).
4. Enter a display name, click "Import", and confirm the progress bar proceeds from QUEUED -> RUNNING -> COMPLETED.
5. Verify the raw file is listed in the raw asset inventory, can be imported as a DuckLake table, and can be queried inside SQLite or DuckDB remote environments.
