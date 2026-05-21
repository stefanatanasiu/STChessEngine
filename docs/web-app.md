# Static Web App

The static web app is provided by the `stchess-web` crate and the files in `crates/stchess-web/static`. It runs the STChessEngine code in the browser through WebAssembly and a Web Worker, so it can be served as plain static files from Azure Storage static website hosting.

## Architecture

- `stchess-core`, `stchess-search`, and `stchess-advisor` remain the engine and advisory layers.
- `stchess-web` exposes a small JSON-over-WASM adapter for browser calls.
- `engine-worker.js` loads `stchess_web.wasm` and keeps search work off the UI thread.
- `app.js`, `index.html`, and `styles.css` provide the local chess board, legal move workflow, FEN/UCI controls, perft, and advisory search UI.

The app is fully client-side. It does not call `stchess-api`, does not require a server process, and does not store secrets in the browser.

## Browser Feature Set

- Local board play with exact legal move validation.
- Click-to-move piece interaction with legal target highlighting.
- UCI move input.
- FEN load and current-FEN refresh.
- Move history and legal move list.
- Promotion selection.
- Board orientation toggle.
- Engine analysis with best move, principal variation, score, nodes, NPS, stop reason, worker counts, PVS re-searches, beta cutoffs, killer/history hits, and SEE prunes.
- ELO, depth, node, fixed time, soft/hard time, game-clock, increment, moves-to-go, RNG seed, and thread fields.
- One-click best-move application.
- Perft probe for local move-generation validation.

The static browser build runs inside one Web Worker. True Lazy SMP shared-hash threading remains available in the native desktop app and API server. Azure Storage static website hosting serves static files and does not provide the response-header setup normally needed for shared-memory Wasm threads.

## Build

Install a Rust toolchain with the browser target:

```sh
rustup target add wasm32-unknown-unknown
```

Use a rustup-managed Cargo for the web build. Some package-manager Rust installs, including Homebrew Rust, do not include the `wasm32-unknown-unknown` standard library even after rustup installs it for a separate toolchain.

Build the static site bundle:

```sh
./scripts/build-web.sh
```

The output directory is `dist/stchess-web` and contains:

- `index.html`
- `404.html`
- `styles.css`
- `app.js`
- `engine-worker.js`
- `stchess_web.wasm`

Because the app uses `fetch` and a Web Worker, preview it over HTTP rather than opening `index.html` directly:

```sh
cd dist/stchess-web
python3 -m http.server 4173
```

Then open `http://127.0.0.1:4173`.

## Azure Storage Static Website Hosting

Azure Storage static website hosting creates a `$web` container for public read-only static content. Use `index.html` as the index document and `404.html` as the error document. File names are case-sensitive.

Enable static website hosting on an existing storage account:

```sh
az storage blob service-properties update \
  --account-name <storage-account-name> \
  --static-website \
  --index-document index.html \
  --404-document 404.html \
  --auth-mode login
```

Upload the built app:

```sh
az storage blob upload-batch \
  --account-name <storage-account-name> \
  --destination '$web' \
  --source dist/stchess-web \
  --overwrite \
  --auth-mode login
```

If the `.wasm` blob is not served with the expected content type, set it explicitly:

```sh
az storage blob update \
  --account-name <storage-account-name> \
  --container-name '$web' \
  --name stchess_web.wasm \
  --content-type application/wasm \
  --auth-mode login
```

The identity uploading files should have data-plane permission such as Storage Blob Data Contributor on the storage account or `$web` container. The app itself does not need Azure credentials at runtime.

Official Azure Storage references used for these commands:

- https://learn.microsoft.com/azure/storage/blobs/storage-blob-static-website
- https://learn.microsoft.com/azure/storage/blobs/storage-blob-static-website-how-to