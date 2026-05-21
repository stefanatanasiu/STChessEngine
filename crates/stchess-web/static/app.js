const START_FEN = "startpos";
const PIECES = {
  P: "♙",
  N: "♘",
  B: "♗",
  R: "♖",
  Q: "♕",
  K: "♔",
  p: "♟",
  n: "♞",
  b: "♝",
  r: "♜",
  q: "♛",
  k: "♚",
};

const state = {
  fen: START_FEN,
  sideToMove: "white",
  statusLabel: "loading",
  legalMoves: [],
  selectedSquare: null,
  lastMove: null,
  orientation: "white",
  advice: null,
  perft: null,
  moveHistory: [],
  busy: false,
};

const refs = {
  board: document.querySelector("#board"),
  side: document.querySelector("#side-to-move"),
  status: document.querySelector("#status"),
  legalCount: document.querySelector("#legal-count"),
  message: document.querySelector("#message"),
  moveHistory: document.querySelector("#move-history"),
  legalMoves: document.querySelector("#legal-moves"),
  fenInput: document.querySelector("#fen-input"),
  uciInput: document.querySelector("#uci-input"),
  promotion: document.querySelector("#promotion"),
  advice: document.querySelector("#advice"),
  perftResult: document.querySelector("#perft-result"),
  perftDepth: document.querySelector("#perft-depth"),
  busy: document.querySelector("#busy"),
};

let nextRequestId = 1;
const pending = new Map();
const worker = new Worker(new URL("./engine-worker.js", import.meta.url), { type: "module" });

worker.onmessage = (event) => {
  const { id, response } = event.data;
  const handlers = pending.get(id);
  if (!handlers) {
    return;
  }
  pending.delete(id);
  handlers.resolve(response);
};

worker.onerror = (event) => {
  for (const handlers of pending.values()) {
    handlers.reject(new Error(event.message));
  }
  pending.clear();
};

function engine(request) {
  const id = nextRequestId++;
  return new Promise((resolve, reject) => {
    pending.set(id, { resolve, reject });
    worker.postMessage({ id, request });
  });
}

async function engineData(request) {
  setBusy(true);
  try {
    const response = await engine(request);
    if (!response.ok) {
      throw new Error(response.error || "engine request failed");
    }
    showMessage("");
    return response.data;
  } catch (error) {
    showMessage(error instanceof Error ? error.message : String(error));
    throw error;
  } finally {
    setBusy(false);
  }
}

function setBusy(value) {
  state.busy = value;
  refs.busy.hidden = !value;
  document.body.classList.toggle("is-busy", value);
}

function showMessage(message) {
  refs.message.textContent = message;
  refs.message.hidden = message.length === 0;
}

function parseBoard(fen) {
  const board = new Map();
  const placement = fen.split(" ")[0];
  if (!placement || placement === "startpos") {
    return board;
  }

  const ranks = placement.split("/");
  for (let rankIndex = 0; rankIndex < ranks.length; rankIndex += 1) {
    let file = 0;
    const rank = 7 - rankIndex;
    for (const char of ranks[rankIndex]) {
      if (/\d/.test(char)) {
        file += Number(char);
      } else {
        board.set(squareName(file, rank), char);
        file += 1;
      }
    }
  }
  return board;
}

function squareName(file, rank) {
  return `${String.fromCharCode(97 + file)}${rank + 1}`;
}

function squareForCell(row, column) {
  const rank = state.orientation === "white" ? 7 - row : row;
  const file = state.orientation === "white" ? column : 7 - column;
  return squareName(file, rank);
}

function squareParts(square) {
  return {
    file: square.charCodeAt(0) - 97,
    rank: Number(square[1]) - 1,
  };
}

function render() {
  refs.side.textContent = state.sideToMove;
  refs.status.textContent = state.statusLabel;
  refs.legalCount.textContent = String(state.legalMoves.length);
  refs.fenInput.value = state.fen;
  renderBoard();
  renderMoveHistory();
  renderLegalMoves();
  renderAdvice();
  renderPerft();
}

function renderBoard() {
  const board = parseBoard(state.fen);
  const targets = selectedMoves().map((move) => move.to);
  const bestMove = state.advice?.report?.search?.best_move || null;
  refs.board.replaceChildren();

  for (let row = 0; row < 8; row += 1) {
    for (let column = 0; column < 8; column += 1) {
      const square = squareForCell(row, column);
      const piece = board.get(square);
      const button = document.createElement("button");
      const { file, rank } = squareParts(square);
      button.type = "button";
      button.className = `square ${(file + rank) % 2 === 0 ? "dark" : "light"}`;
      button.dataset.square = square;
      button.title = square;
      button.textContent = piece ? PIECES[piece] : "";
      if (piece && piece === piece.toUpperCase()) {
        button.classList.add("white-piece");
      }
      if (piece && piece === piece.toLowerCase()) {
        button.classList.add("black-piece");
      }
      if (state.selectedSquare === square) {
        button.classList.add("selected");
      }
      if (targets.includes(square)) {
        button.classList.add("target");
      }
      if (state.lastMove && (state.lastMove.from === square || state.lastMove.to === square)) {
        button.classList.add("last-move");
      }
      if (bestMove && (bestMove.slice(0, 2) === square || bestMove.slice(2, 4) === square)) {
        button.classList.add("best-move");
      }
      button.addEventListener("click", () => handleSquareClick(square));
      refs.board.append(button);
    }
  }
}

function renderMoveHistory() {
  refs.moveHistory.replaceChildren();
  state.moveHistory.forEach((uci, index) => {
    const item = document.createElement("li");
    item.textContent = `${index + 1}. ${uci}`;
    refs.moveHistory.append(item);
  });
}

function renderLegalMoves() {
  refs.legalMoves.replaceChildren();
  state.legalMoves.forEach((move) => {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "move-chip";
    button.textContent = move.uci;
    button.addEventListener("click", () => applyMove(move.uci));
    refs.legalMoves.append(button);
  });
}

function renderAdvice() {
  refs.advice.replaceChildren();
  if (!state.advice) {
    refs.advice.textContent = "No analysis yet";
    return;
  }

  const { report } = state.advice;
  const search = report.search;
  const rows = [
    ["Static", formatCp(report.static_eval_cp)],
    ["Search", formatCp(search.score_cp)],
    ["Best", search.best_move || "none"],
    ["PV", search.pv.length ? search.pv.join(" ") : "none"],
    ["Depth", String(search.depth)],
    ["Nodes", String(search.nodes)],
    ["NPS", String(search.nps)],
    ["Stop", search.stop_reason],
    ["Workers", `${search.completed_workers}/${search.workers}`],
    ["PVS", String(search.pvs_researches)],
    ["Cutoffs", String(search.beta_cutoffs)],
    ["SEE prunes", String(search.see_prunes)],
    ["Killer hits", String(search.killer_hits)],
    ["History hits", String(search.history_hits)],
  ];

  if (search.strength) {
    rows.push(["ELO", `${search.strength.requested_elo} -> ${search.strength.effective_elo}`]);
    rows.push(["Rank", search.strength.selected_move_rank ?? "none"]);
    rows.push(["Loss", `${search.strength.estimated_loss_cp ?? 0} cp`]);
  }

  const dl = document.createElement("dl");
  rows.forEach(([label, value]) => {
    const dt = document.createElement("dt");
    const dd = document.createElement("dd");
    dt.textContent = label;
    dd.textContent = String(value);
    dl.append(dt, dd);
  });
  refs.advice.append(dl);
}

function renderPerft() {
  refs.perftResult.textContent = state.perft
    ? `Depth ${state.perft.report.depth}: ${state.perft.report.nodes} nodes in ${state.perft.report.elapsed_ms} ms`
    : "";
}

function selectedMoves() {
  if (!state.selectedSquare) {
    return [];
  }
  return state.legalMoves.filter((move) => move.from === state.selectedSquare);
}

function handleSquareClick(square) {
  if (state.busy) {
    return;
  }

  if (state.selectedSquare) {
    if (state.selectedSquare === square) {
      state.selectedSquare = null;
      renderBoard();
      return;
    }

    const candidates = selectedMoves().filter((move) => move.to === square);
    if (candidates.length > 0) {
      const move = chooseMove(candidates);
      applyMove(move.uci);
      return;
    }
  }

  const piece = parseBoard(state.fen).get(square);
  if (piece && pieceColor(piece) === state.sideToMove) {
    state.selectedSquare = square;
  } else {
    state.selectedSquare = null;
  }
  renderBoard();
}

function chooseMove(candidates) {
  const promotion = refs.promotion.value;
  return (
    candidates.find((move) => move.promotion === promotion) ||
    candidates.find((move) => move.promotion === "queen") ||
    candidates[0]
  );
}

function pieceColor(piece) {
  return piece === piece.toUpperCase() ? "white" : "black";
}

function formatCp(scoreCp) {
  return (scoreCp / 100).toFixed(2);
}

function settingNumber(name) {
  const enabled = document.querySelector(`#${name}-enabled`).checked;
  if (!enabled) {
    return null;
  }
  const input = document.querySelector(`#${name}`);
  const value = Number(input.value);
  return Number.isFinite(value) ? value : null;
}

function readSettings() {
  return {
    depth: settingNumber("depth"),
    elo: settingNumber("elo"),
    nodes: settingNumber("nodes"),
    time_ms: settingNumber("time-ms"),
    soft_time_ms: settingNumber("soft-ms"),
    hard_time_ms: settingNumber("hard-ms"),
    remaining_time_ms: settingNumber("remaining-ms"),
    increment_ms: settingNumber("increment-ms"),
    moves_to_go: settingNumber("moves-to-go"),
    threads: settingNumber("threads"),
    rng_seed: settingNumber("rng-seed"),
  };
}

async function loadPosition(fen, resetHistory = false) {
  const data = await engineData({ action: "position", fen });
  state.fen = data.fen;
  state.sideToMove = data.side_to_move;
  state.statusLabel = data.status_label;
  state.legalMoves = data.legal_moves;
  state.selectedSquare = null;
  state.advice = null;
  state.perft = null;
  state.lastMove = null;
  if (resetHistory) {
    state.moveHistory = [];
  }
  render();
}

async function applyMove(uci) {
  const data = await engineData({ action: "apply_move", fen: state.fen, uci });
  state.fen = data.position.fen;
  state.sideToMove = data.position.side_to_move;
  state.statusLabel = data.position.status_label;
  state.legalMoves = data.position.legal_moves;
  state.selectedSquare = null;
  state.lastMove = { from: data.played.slice(0, 2), to: data.played.slice(2, 4) };
  state.moveHistory.push(data.played);
  state.advice = null;
  state.perft = null;
  refs.uciInput.value = "";
  render();
}

async function analyze() {
  state.advice = await engineData({
    action: "analyze",
    fen: state.fen,
    settings: readSettings(),
  });
  render();
}

async function playBest() {
  if (!state.advice) {
    await analyze();
  }
  const bestMove = state.advice?.report?.search?.best_move;
  if (bestMove) {
    await applyMove(bestMove);
  } else {
    showMessage("no best move available");
  }
}

async function runPerft() {
  state.perft = await engineData({
    action: "perft",
    fen: state.fen,
    depth: Number(refs.perftDepth.value),
  });
  renderPerft();
}

function bindControls() {
  document.querySelector("#new-game").addEventListener("click", () => loadPosition(START_FEN, true));
  document.querySelector("#flip-board").addEventListener("click", () => {
    state.orientation = state.orientation === "white" ? "black" : "white";
    renderBoard();
  });
  document.querySelector("#analyze").addEventListener("click", analyze);
  document.querySelector("#play-best").addEventListener("click", playBest);
  document.querySelector("#load-fen").addEventListener("click", () => loadPosition(refs.fenInput.value, true));
  document.querySelector("#current-fen").addEventListener("click", () => {
    refs.fenInput.value = state.fen;
  });
  document.querySelector("#apply-uci").addEventListener("click", () => applyMove(refs.uciInput.value));
  document.querySelector("#run-perft").addEventListener("click", runPerft);
}

bindControls();
loadPosition(START_FEN, true).catch(() => render());