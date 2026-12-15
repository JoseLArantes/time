(() => {
  const PRESETS = {
    deep: {
      score: 88,
      state: "High focus",
      tone: "emerald",
      activeTime: "4h 12m active",
      inputs: [
        { name: "Zed", time: "2h 18m" },
        { name: "Terminal", time: "1h 04m" },
        { name: "Linear", time: "31m" },
        { name: "Safari · docs.rs", time: "19m" }
      ],
      outcomes: [
        { name: "Development", time: "3h 22m", color: "#34D399" },
        { name: "Planning", time: "31m", color: "#34D399" },
        { name: "Research", time: "19m", color: "#34D399" },
        { name: "Messaging", time: "0m", color: "#E8B86D" }
      ]
    },
    balanced: {
      score: 61,
      state: "Balanced",
      tone: "gold",
      activeTime: "5h 40m active",
      inputs: [
        { name: "Figma", time: "2h 05m" },
        { name: "Safari", time: "1h 42m" },
        { name: "Slack", time: "1h 12m" },
        { name: "Mail", time: "41m" }
      ],
      outcomes: [
        { name: "Design", time: "2h 05m", color: "#34D399" },
        { name: "Browsers", time: "1h 42m", color: "#E8B86D" },
        { name: "Communication", time: "1h 53m", color: "#E8B86D" },
        { name: "Entertainment", time: "0m", color: "#E06C75" }
      ]
    },
    distracted: {
      score: 34,
      state: "Distracted",
      tone: "coral",
      activeTime: "2h 55m active",
      inputs: [
        { name: "YouTube", time: "1h 18m" },
        { name: "Reddit", time: "42m" },
        { name: "Slack", time: "35m" },
        { name: "Notes", time: "20m" }
      ],
      outcomes: [
        { name: "Entertainment", time: "1h 18m", color: "#E06C75" },
        { name: "Social", time: "42m", color: "#E06C75" },
        { name: "Communication", time: "35m", color: "#E8B86D" },
        { name: "Writing", time: "20m", color: "#34D399" }
      ]
    }
  };

  const flowBoard = document.getElementById("flowBoard");
  const flowInputs = document.getElementById("flowInputs");
  const flowOutcomes = document.getElementById("flowOutcomes");
  const pulseScore = document.getElementById("pulseScore");
  const pulseState = document.getElementById("pulseState");
  const pulseActiveTime = document.getElementById("pulseActiveTime");

  function renderPreset(key) {
    const data = PRESETS[key];
    if (!data || !flowBoard) return;

    flowBoard.setAttribute("data-tone", data.tone);
    pulseScore.textContent = String(data.score);
    pulseState.textContent = data.state;
    pulseActiveTime.textContent = data.activeTime;

    flowInputs.innerHTML = data.inputs
      .map(
        (item) => `
          <li class="flow-node">
            <span class="flow-node-name">${item.name}</span>
            <span class="flow-node-val mono">${item.time}</span>
          </li>
        `
      )
      .join("");

    flowOutcomes.innerHTML = data.outcomes
      .map(
        (item, idx) => {
          const wire = document.getElementById(`wireOut${idx}`);
          if (wire) {
            wire.style.stroke = item.color;
          }
          return `
            <li class="flow-node">
              <span class="flow-node-dot" style="background:${item.color}"></span>
              <span class="flow-node-name">${item.name}</span>
              <span class="flow-node-val mono">${item.time}</span>
            </li>
          `;
        }
      )
      .join("");
  }

  document.querySelectorAll(".preset-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      document.querySelectorAll(".preset-btn").forEach((b) => {
        b.classList.remove("is-active");
        b.setAttribute("aria-pressed", "false");
      });
      btn.classList.add("is-active");
      btn.setAttribute("aria-pressed", "true");
      renderPreset(btn.getAttribute("data-preset"));
    });
  });

  renderPreset("deep");

  // Interactive Menu Bar Timer Demo
  let timerSeconds = 24 * 60 + 18;
  let timerRunning = true;
  const menuBarClock = document.getElementById("menuBarClock");
  const runningClock = document.getElementById("demoRunningClock");
  const runningLabel = document.getElementById("demoRunningLabel");
  const playBtn = document.getElementById("demoPlayBtn");
  const playIcon = document.getElementById("demoPlayIcon");

  function formatClock(totalSecs) {
    const h = Math.floor(totalSecs / 3600);
    const m = Math.floor((totalSecs % 3600) / 60);
    const s = totalSecs % 60;
    return [h, m, s].map((n) => String(n).padStart(2, "0")).join(":");
  }

  function syncClock() {
    const str = formatClock(timerSeconds);
    if (menuBarClock) menuBarClock.textContent = str;
    if (runningClock) runningClock.textContent = str;
  }

  setInterval(() => {
    if (timerRunning) {
      timerSeconds += 1;
      syncClock();
    }
  }, 1000);

  if (playBtn && playIcon) {
    playBtn.addEventListener("click", () => {
      timerRunning = !timerRunning;
      playIcon.innerHTML = timerRunning
        ? '<rect x="3.5" y="3" width="3" height="10" rx="0.8"/><rect x="9.5" y="3" width="3" height="10" rx="0.8"/>'
        : '<path d="M4.5 3.2L13 8l-8.5 4.8V3.2z"/>';
    });
  }

  document.querySelectorAll(".cat-pill").forEach((pill) => {
    pill.addEventListener("click", () => {
      document.querySelectorAll(".cat-pill").forEach((p) => p.classList.remove("is-selected"));
      pill.classList.add("is-selected");
      if (runningLabel) {
        runningLabel.textContent = pill.getAttribute("data-cat") || "Uncategorized";
      }
    });
  });

  // Interactive Invoice Rounding & Rate Studio
  const SESSIONS = [
    { name: "Architecture & API review", exactSecs: 5220 },
    { name: "SwiftUI dashboard polish", exactSecs: 4380 },
    { name: "Client sync & scope notes", exactSecs: 2520 }
  ];

  let roundingMode = "exact";
  let hourlyRate = 100;
  const invoiceRows = document.getElementById("invoiceRows");
  const invoiceTotalHours = document.getElementById("invoiceTotalHours");
  const invoiceTotalAmount = document.getElementById("invoiceTotalAmount");

  function applyRounding(secs, mode) {
    if (mode === "up15") {
      return Math.ceil(secs / 900) * 900;
    }
    return secs;
  }

  function formatDuration(secs) {
    const h = Math.floor(secs / 3600);
    const m = Math.floor((secs % 3600) / 60);
    return h > 0 ? `${h}h ${String(m).padStart(2, "0")}m` : `${m}m`;
  }

  function renderInvoice() {
    if (!invoiceRows) return;
    let totalBillableSecs = 0;

    invoiceRows.innerHTML = SESSIONS.map((row) => {
      const billable = applyRounding(row.exactSecs, roundingMode);
      totalBillableSecs += billable;
      const amount = (billable / 3600) * hourlyRate;
      return `
        <tr>
          <td>${row.name}</td>
          <td class="num mono">${formatDuration(row.exactSecs)}</td>
          <td class="num mono">${formatDuration(billable)}</td>
          <td class="num mono">$${amount.toFixed(2)}</td>
        </tr>
      `;
    }).join("");

    const hours = totalBillableSecs / 3600;
    const totalDue = hours * hourlyRate;
    if (invoiceTotalHours) invoiceTotalHours.textContent = `${hours.toFixed(2)} hrs`;
    if (invoiceTotalAmount) invoiceTotalAmount.textContent = `$${totalDue.toFixed(2)}`;
  }

  document.querySelectorAll("[data-rounding]").forEach((btn) => {
    btn.addEventListener("click", () => {
      document.querySelectorAll("[data-rounding]").forEach((b) => {
        b.classList.remove("is-active");
        b.setAttribute("aria-pressed", "false");
      });
      btn.classList.add("is-active");
      btn.setAttribute("aria-pressed", "true");
      roundingMode = btn.getAttribute("data-rounding");
      renderInvoice();
    });
  });

  document.querySelectorAll("[data-rate]").forEach((btn) => {
    btn.addEventListener("click", () => {
      document.querySelectorAll("[data-rate]").forEach((b) => {
        b.classList.remove("is-active");
        b.setAttribute("aria-pressed", "false");
      });
      btn.classList.add("is-active");
      btn.setAttribute("aria-pressed", "true");
      hourlyRate = Number(btn.getAttribute("data-rate")) || 100;
      renderInvoice();
    });
  });

  renderInvoice();
})();
