(() => {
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
