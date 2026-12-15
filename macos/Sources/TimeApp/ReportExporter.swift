import AppKit
import Foundation
import UniformTypeIdentifiers
import WebKit

struct ReportGroupRow: Identifiable {
    let id: String
    let label: String
    let exactSecs: Int64
    let roundedSecs: Int64
    let count: Int
}

@MainActor
enum ReportExporter {
    static func buildHTML(
        source: ReportSource,
        grouping: ReportGrouping,
        rounding: RoundingPolicy,
        fromTs: Int64,
        toTs: Int64,
        groups: [ReportGroupRow],
        items: [ReportLineItem],
        invoice: InvoiceConfig
    ) -> String {
        let totalExact = items.reduce(Int64(0)) { $0 + $1.exactSecs }
        let totalRounded = items.reduce(Int64(0)) { $0 + $1.roundedSecs }
        let billableHours = Double(totalRounded) / 3600.0
        let totalAmount = billableHours * invoice.hourlyRate
        let daySpan = max(1, Int(((toTs - fromTs) / 86_400) + 1))
        let avgSecs = totalRounded / Int64(daySpan)

        let docTitle = invoice.enabled ? "Invoice \(escapeHTML(invoice.invoiceNumber))" : "Time Activity Report"
        let periodStr = "\(Formatters.shortDate(fromTs)) — \(Formatters.shortDate(toTs))"

        let issuerBlock: String = {
            let name = invoice.issuerName.trimmingCharacters(in: .whitespacesAndNewlines)
            if invoice.enabled {
                let client = invoice.clientName.trimmingCharacters(in: .whitespacesAndNewlines)
                return """
                <div class="meta-grid">
                  <div><span class="meta-label">FROM</span><div class="meta-val">\(escapeHTML(name.isEmpty ? "—" : name))</div></div>
                  <div><span class="meta-label">BILL TO</span><div class="meta-val">\(escapeHTML(client.isEmpty ? "—" : client))</div></div>
                  <div><span class="meta-label">INVOICE #</span><div class="meta-val mono">\(escapeHTML(invoice.invoiceNumber))</div></div>
                  <div><span class="meta-label">PERIOD</span><div class="meta-val mono">\(periodStr)</div></div>
                </div>
                """
            }
            let byLine = name.isEmpty ? "" : "<div><span class=\"meta-label\">PREPARED BY</span><div class=\"meta-val\">\(escapeHTML(name))</div></div>"
            return """
            <div class="meta-grid">
              \(byLine)
              <div><span class="meta-label">SOURCE</span><div class="meta-val">\(escapeHTML(source.rawValue))</div></div>
              <div><span class="meta-label">PERIOD</span><div class="meta-val mono">\(periodStr)</div></div>
              <div><span class="meta-label">ROUNDING</span><div class="meta-val">\(escapeHTML(rounding.rawValue))</div></div>
            </div>
            """
        }()

        let maxGroupSecs = max(Int64(1), groups.map(\.roundedSecs).max() ?? 1)
        let groupRowsHTML = groups.map { g in
            let pct = Int((Double(g.roundedSecs) / Double(max(1, totalRounded)) * 100.0).rounded())
            let barW = Int((Double(g.roundedSecs) / Double(maxGroupSecs) * 100.0).rounded())
            let amtCol = invoice.enabled
                ? "<td class=\"num mono\">\(Formatters.currency((Double(g.roundedSecs) / 3600.0) * invoice.hourlyRate, symbol: invoice.currencySymbol))</td>"
                : ""
            return """
            <tr>
              <td>\(escapeHTML(g.label))</td>
              <td><div class="bar-track"><div class="bar-fill" style="width: \(barW)%;"></div></div></td>
              <td class="num mono">\(pct)%</td>
              <td class="num mono">\(Formatters.duration(g.roundedSecs))</td>
              \(amtCol)
            </tr>
            """
        }.joined(separator: "\n")

        let itemRowsHTML = items.prefix(500).map { item in
            let amtCol = invoice.enabled
                ? "<td class=\"num mono\">\(Formatters.currency((Double(item.roundedSecs) / 3600.0) * invoice.hourlyRate, symbol: invoice.currencySymbol))</td>"
                : ""
            let windowStr = "\(Formatters.timeOfDay(item.startTs))–\(Formatters.timeOfDay(item.endTs))"
            return """
            <tr>
              <td class="mono">\(Formatters.shortDate(item.startTs))</td>
              <td class="mono">\(windowStr)</td>
              <td><strong>\(escapeHTML(item.title))</strong>\(item.detail.isEmpty ? "" : "<div class=\"sub\">\(escapeHTML(item.detail))</div>")</td>
              <td>\(escapeHTML(item.categoryName))</td>
              <td class="num mono">\(Formatters.duration(item.roundedSecs))</td>
              \(amtCol)
            </tr>
            """
        }.joined(separator: "\n")

        let invoiceTotalHTML = invoice.enabled ? """
        <div class="invoice-total">
          <div>
            <div class="meta-label">RATE</div>
            <div class="mono">\(Formatters.currency(invoice.hourlyRate, symbol: invoice.currencySymbol))/hr · \(String(format: "%.2f", billableHours)) hrs (\(escapeHTML(rounding.rawValue)))</div>
          </div>
          <div style="text-align:right;">
            <div class="meta-label">TOTAL DUE</div>
            <div class="total-amount mono">\(Formatters.currency(totalAmount, symbol: invoice.currencySymbol))</div>
          </div>
        </div>
        \(invoice.notes.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? "" : "<p class=\"notes\">\(escapeHTML(invoice.notes))</p>")
        """ : ""

        let fourthKpi = invoice.enabled
            ? "<div class=\"kpi\"><div class=\"kpi-label\">TOTAL DUE</div><div class=\"kpi-val mono\">\(Formatters.currency(totalAmount, symbol: invoice.currencySymbol))</div></div>"
            : "<div class=\"kpi\"><div class=\"kpi-label\">DAILY AVG</div><div class=\"kpi-val mono\">\(Formatters.duration(avgSecs))</div></div>"

        return """
        <!doctype html>
        <html lang="en">
        <head>
        <meta charset="utf-8" />
        <title>\(docTitle)</title>
        <style>
          * { box-sizing: border-box; }
          body { font-family: -apple-system, BlinkMacSystemFont, "Inter", "Segoe UI", sans-serif; color: #111827; margin: 32px auto; max-width: 900px; padding: 0 24px; font-size: 13px; line-height: 1.45; }
          .mono { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-variant-numeric: tabular-nums; }
          .header { display: flex; justify-content: space-between; align-items: flex-end; border-bottom: 2px solid #111827; padding-bottom: 14px; margin-bottom: 18px; }
          .brand { font-size: 11px; font-weight: 700; letter-spacing: 0.2em; color: #6B7280; text-transform: uppercase; }
          h1 { margin: 4px 0 0; font-size: 24px; font-weight: 700; }
          .meta-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(160px, 1fr)); gap: 12px; background: #F9FAFB; border: 1px solid #E5E7EB; border-radius: 8px; padding: 12px 14px; margin-bottom: 18px; }
          .meta-label { font-size: 10px; font-weight: 600; letter-spacing: 0.08em; color: #6B7280; text-transform: uppercase; }
          .meta-val { font-size: 13px; font-weight: 600; margin-top: 2px; }
          .kpis { display: grid; grid-template-columns: repeat(4, 1fr); gap: 10px; margin-bottom: 22px; }
          .kpi { border: 1px solid #E5E7EB; border-radius: 8px; padding: 10px 12px; }
          .kpi-label { font-size: 10px; font-weight: 600; letter-spacing: 0.06em; color: #6B7280; }
          .kpi-val { font-size: 18px; font-weight: 700; margin-top: 4px; }
          h2 { font-size: 13px; text-transform: uppercase; letter-spacing: 0.08em; color: #4B5563; margin: 22px 0 8px; }
          table { width: 100%; border-collapse: collapse; margin-bottom: 18px; }
          th { text-align: left; font-size: 10px; text-transform: uppercase; letter-spacing: 0.06em; color: #6B7280; border-bottom: 1px solid #D1D5DB; padding: 7px 8px; }
          td { padding: 7px 8px; border-bottom: 1px solid #F3F4F6; vertical-align: top; }
          th.num, td.num { text-align: right; }
          .sub { font-size: 11px; color: #6B7280; margin-top: 2px; }
          .bar-track { width: 140px; height: 8px; background: #F3F4F6; border-radius: 4px; overflow: hidden; }
          .bar-fill { height: 100%; background: #D97706; }
          .invoice-total { display: flex; justify-content: space-between; align-items: center; background: #111827; color: #F9FAFB; border-radius: 8px; padding: 14px 18px; margin-top: 12px; }
          .invoice-total .meta-label { color: #9CA3AF; }
          .total-amount { font-size: 22px; font-weight: 700; color: #FBBF24; }
          .notes { font-size: 12px; color: #4B5563; margin-top: 10px; }
          .footer { margin-top: 24px; font-size: 11px; color: #9CA3AF; text-align: center; }
        </style>
        </head>
        <body>
          <div class="header">
            <div>
              <div class="brand">TIME · LOCAL ACTIVITY & BILLING</div>
              <h1>\(docTitle)</h1>
            </div>
            <div class="mono" style="font-size:11px;color:#6B7280;">Generated \(Formatters.shortDate(Int64(Date().timeIntervalSince1970)))</div>
          </div>
          \(issuerBlock)
          <div class="kpis">
            <div class="kpi"><div class="kpi-label">BILLABLE / ROUNDED</div><div class="kpi-val mono">\(Formatters.duration(totalRounded))</div></div>
            <div class="kpi"><div class="kpi-label">EXACT TIME</div><div class="kpi-val mono">\(Formatters.duration(totalExact))</div></div>
            <div class="kpi"><div class="kpi-label">ITEMS</div><div class="kpi-val mono">\(items.count)</div></div>
            \(fourthKpi)
          </div>
          <h2>Breakdown by \(escapeHTML(grouping.rawValue))</h2>
          <table>
            <thead><tr><th>Group</th><th>Share</th><th class="num">%</th><th class="num">Duration</th>\(invoice.enabled ? "<th class=\"num\">Amount</th>" : "")</tr></thead>
            <tbody>\(groupRowsHTML)</tbody>
          </table>
          <h2>Itemized Activity</h2>
          <table>
            <thead><tr><th>Date</th><th>Window</th><th>Description / App</th><th>Category</th><th class="num">Duration</th>\(invoice.enabled ? "<th class=\"num\">Amount</th>" : "")</tr></thead>
            <tbody>\(itemRowsHTML)</tbody>
          </table>
          \(invoiceTotalHTML)
          <div class="footer">Generated locally by Time · 100% private on-device data</div>
        </body>
        </html>
        """
    }

    static func exportHTML(html: String, defaultFilename: String) {
        let panel = NSSavePanel()
        panel.nameFieldStringValue = "\(defaultFilename).html"
        panel.allowedContentTypes = [.html]
        if panel.runModal() == .OK, let url = panel.url {
            try? html.write(to: url, atomically: true, encoding: .utf8)
        }
    }

    static func exportPDF(html: String, defaultFilename: String) async throws {
        let panel = NSSavePanel()
        panel.nameFieldStringValue = "\(defaultFilename).pdf"
        panel.allowedContentTypes = [.pdf]
        guard panel.runModal() == .OK, let url = panel.url else { return }

        let pdfData = try await renderPDFData(from: html)
        try pdfData.write(to: url, options: .atomic)
    }

    private static func renderPDFData(from html: String) async throws -> Data {
        let webView = WKWebView(frame: NSRect(x: 0, y: 0, width: 794, height: 1123))
        let delegate = NavigationWaiter()
        webView.navigationDelegate = delegate

        try await withCheckedThrowingContinuation { (cont: CheckedContinuation<Void, Error>) in
            delegate.onFinish = { result in
                cont.resume(with: result)
            }
            webView.loadHTMLString(html, baseURL: nil)
        }

        let config = WKPDFConfiguration()
        return try await webView.pdf(configuration: config)
    }

    private static func escapeHTML(_ str: String) -> String {
        str
            .replacingOccurrences(of: "&", with: "&amp;")
            .replacingOccurrences(of: "<", with: "&lt;")
            .replacingOccurrences(of: ">", with: "&gt;")
            .replacingOccurrences(of: "\"", with: "&quot;")
    }
}

private final class NavigationWaiter: NSObject, WKNavigationDelegate {
    var onFinish: ((Result<Void, Error>) -> Void)?

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        onFinish?(.success(()))
        onFinish = nil
    }

    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
        onFinish?(.failure(error))
        onFinish = nil
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        onFinish?(.failure(error))
        onFinish = nil
    }
}
