import SwiftUI

struct ReportsView: View {
    @ObservedObject var store: AppStore

    @State private var source: ReportSource = .combined
    @State private var datePreset: ReportDatePreset = .last7Days
    @State private var customStart: Date = Calendar.current.date(byAdding: .day, value: -6, to: Date()) ?? Date()
    @State private var customEnd: Date = Date()
    @State private var selectedCategory: String = "all"
    @State private var productivityFilter: ProductivityFilter = .all
    @State private var grouping: ReportGrouping = .category
    @State private var rounding: RoundingPolicy = .none
    @State private var includeAfk: Bool = false

    @State private var invoice = InvoiceConfig(
        enabled: false,
        issuerName: UserDefaults.standard.string(forKey: "time_invoice_issuer_name") ?? "",
        clientName: "",
        invoiceNumber: "INV-\(Formatters.shortDate(Int64(Date().timeIntervalSince1970)).replacingOccurrences(of: "-", with: ""))",
        hourlyRate: 100.0,
        currencySymbol: "$",
        notes: "Thank you for your business."
    )

    @State private var fetchedSummary: SummaryResponse = .empty
    @State private var fetchedTimeline: [TimelineEntry] = []
    @State private var fetchedManual: [ManualEntry] = []
    @State private var isLoading = false
    @State private var exportStatus: String?

    private var activeWindow: (from: Int64, to: Int64) {
        let pair = datePreset == .custom ? (customStart, customEnd) : datePreset.dateRange()
        let f = Int64(min(pair.0, pair.1).timeIntervalSince1970)
        let t = Int64(max(pair.0, pair.1).timeIntervalSince1970)
        return (f, t)
    }

    private var lineItems: [ReportLineItem] {
        let q = store.searchQuery.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        var items: [ReportLineItem] = []

        if source == .manual || source == .combined {
            for entry in fetchedManual {
                let end = entry.endTs ?? store.nowEpoch
                let exact = max(0, end - entry.startTs)
                let catName = entry.categoryName ?? "Uncategorized"
                let score = store.categories.first { $0.id == entry.categoryId }?.productivityScore ?? 0

                if selectedCategory != "all" && catName != selectedCategory { continue }
                if !productivityFilter.matches(score: score) { continue }
                if !q.isEmpty {
                    let hit = entry.description.lowercased().contains(q)
                        || catName.lowercased().contains(q)
                    if !hit { continue }
                }

                items.append(
                    ReportLineItem(
                        id: "m-\(entry.id)",
                        sourceLabel: "Manual",
                        startTs: entry.startTs,
                        endTs: end,
                        title: entry.description.isEmpty ? "(No description)" : entry.description,
                        detail: "Manual timer",
                        categoryName: catName,
                        productivityScore: score,
                        exactSecs: exact,
                        roundedSecs: rounding.apply(seconds: exact),
                        isAfk: false
                    )
                )
            }
        }

        if source == .automatic || source == .combined {
            let mergedAuto = TimelineEntry.mergeSequential(fetchedTimeline)
            for span in mergedAuto {
                if !includeAfk && span.isAfk { continue }
                if selectedCategory != "all" && span.categoryName != selectedCategory { continue }
                if !productivityFilter.matches(score: span.productivityScore) { continue }
                if !q.isEmpty {
                    let hit = span.appName.lowercased().contains(q)
                        || (span.windowTitle?.lowercased().contains(q) ?? false)
                        || span.categoryName.lowercased().contains(q)
                    if !hit { continue }
                }

                items.append(
                    ReportLineItem(
                        id: "a-\(span.id)",
                        sourceLabel: "Auto",
                        startTs: span.startTs,
                        endTs: span.endTs,
                        title: span.appName,
                        detail: span.windowTitle ?? "",
                        categoryName: span.categoryName,
                        productivityScore: span.productivityScore,
                        exactSecs: span.durationSecs,
                        roundedSecs: rounding.apply(seconds: span.durationSecs),
                        isAfk: span.isAfk
                    )
                )
            }
        }

        return items.sorted { $0.startTs > $1.startTs }
    }

    private var groupedRows: [ReportGroupRow] {
        var map: [String: (exact: Int64, rounded: Int64, count: Int)] = [:]
        for item in lineItems {
            let key: String = switch grouping {
            case .category: item.categoryName
            case .day: Formatters.shortDate(item.startTs)
            case .appOrTask: item.title
            }
            let cur = map[key] ?? (0, 0, 0)
            map[key] = (cur.exact + item.exactSecs, cur.rounded + item.roundedSecs, cur.count + 1)
        }
        return map.map { key, val in
            ReportGroupRow(id: key, label: key, exactSecs: val.exact, roundedSecs: val.rounded, count: val.count)
        }
        .sorted { $0.roundedSecs > $1.roundedSecs }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            // Filter Studio Panel
            VStack(alignment: .leading, spacing: 12) {
                HStack(spacing: 10) {
                    Picker("Source", selection: $source) {
                        ForEach(ReportSource.allCases) { s in
                            Text(s.rawValue).tag(s)
                        }
                    }
                    .pickerStyle(.segmented)
                    .frame(maxWidth: 380)

                    Spacer()

                    Toggle("Invoice Mode", isOn: $invoice.enabled)
                        .toggleStyle(.switch)
                        .controlSize(.small)
                        .foregroundColor(TimeTheme.gold)

                    Button {
                        let html = buildCurrentHTML()
                        ReportExporter.exportHTML(html: html, defaultFilename: exportFilename)
                        exportStatus = "Exported HTML report."
                    } label: {
                        Label("Export HTML", systemImage: "doc.richtext")
                            .font(.system(size: 11, weight: .medium))
                            .lineLimit(1)
                            .fixedSize(horizontal: true, vertical: false)
                    }
                    .buttonStyle(.bordered)

                    Button {
                        Task {
                            exportStatus = nil
                            let html = buildCurrentHTML()
                            do {
                                try await ReportExporter.exportPDF(html: html, defaultFilename: exportFilename)
                                exportStatus = "Exported vector PDF."
                            } catch {
                                exportStatus = "PDF export failed: \(error.localizedDescription)"
                            }
                        }
                    } label: {
                        Label("Export PDF", systemImage: "arrow.down.doc.fill")
                            .font(.system(size: 11, weight: .semibold))
                            .lineLimit(1)
                            .fixedSize(horizontal: true, vertical: false)
                    }
                    .buttonStyle(.borderedProminent)
                    .tint(TimeTheme.gold)
                }

                // Date Presets
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        ForEach(ReportDatePreset.allCases) { preset in
                            let active = datePreset == preset
                            Button {
                                datePreset = preset
                            } label: {
                                Text(preset.rawValue)
                                    .font(.system(size: 11, weight: .medium, design: .monospaced))
                                    .foregroundColor(active ? Color(hex: 0x090B0F) : TimeTheme.textSecondary)
                                    .padding(.horizontal, 10)
                                    .padding(.vertical, 5)
                                    .background(active ? TimeTheme.gold : TimeTheme.card)
                                    .clipShape(RoundedRectangle(cornerRadius: 6, style: .continuous))
                            }
                            .buttonStyle(.plain)
                        }

                        if datePreset == .custom {
                            DatePicker("From", selection: $customStart, displayedComponents: [.date])
                                .labelsHidden()
                            Text("→").foregroundColor(TimeTheme.textMuted)
                            DatePicker("To", selection: $customEnd, displayedComponents: [.date])
                                .labelsHidden()
                        }
                    }
                }

                // Secondary Filters
                ViewThatFits(in: .horizontal) {
                    LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 10), count: 5), alignment: .leading, spacing: 10) {
                        secondaryFilterControls
                    }
                    .frame(minWidth: 780)

                    LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 10), count: 2), alignment: .leading, spacing: 10) {
                        secondaryFilterControls
                    }
                }

                if let exportStatus {
                    Text(exportStatus)
                        .font(.system(size: 11))
                        .foregroundColor(TimeTheme.gold)
                }
            }
            .padding(14)
            .obsidianPanel(cornerRadius: 14, background: TimeTheme.panel)

            // Invoice Builder Card
            if invoice.enabled {
                VStack(alignment: .leading, spacing: 10) {
                    HStack {
                        Text("Invoice Details")
                            .font(.system(size: 13, weight: .semibold))
                            .foregroundColor(TimeTheme.gold)
                        Spacer()
                        let billableHrs = Double(lineItems.reduce(Int64(0)) { $0 + $1.roundedSecs }) / 3600.0
                        Text("Billable Total: \(Formatters.currency(billableHrs * invoice.hourlyRate, symbol: invoice.currencySymbol))")
                            .font(.system(size: 13, weight: .bold, design: .monospaced))
                            .foregroundColor(TimeTheme.emerald)
                    }

                    ViewThatFits(in: .horizontal) {
                        LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 10), count: 4), spacing: 10) {
                            invoiceFields
                        }
                        .frame(minWidth: 720)

                        LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 10), count: 2), spacing: 10) {
                            invoiceFields
                        }
                    }

                    VStack(alignment: .leading, spacing: 4) {
                        Text("Notes / Payment Terms")
                            .font(.system(size: 11))
                            .foregroundColor(TimeTheme.textSecondary)
                        TextField("Payment terms or notes", text: $invoice.notes)
                            .textFieldStyle(.roundedBorder)
                    }
                }
                .padding(14)
                .background(TimeTheme.gold.opacity(0.06))
                .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: 14, style: .continuous)
                        .stroke(TimeTheme.gold.opacity(0.28), lineWidth: 1)
                )
            }

            // KPI Strip
            let totalExact = lineItems.reduce(Int64(0)) { $0 + $1.exactSecs }
            let totalRounded = lineItems.reduce(Int64(0)) { $0 + $1.roundedSecs }
            let billableHrs = Double(totalRounded) / 3600.0
            let daysCount = max(1, Int(((activeWindow.to - activeWindow.from) / 86_400) + 1))

            ViewThatFits(in: .horizontal) {
                LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 12), count: 4), spacing: 12) {
                    reportKpiCards(totalExact: totalExact, totalRounded: totalRounded, billableHrs: billableHrs, daysCount: daysCount)
                }
                .frame(minWidth: 760)

                LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 12), count: 2), spacing: 12) {
                    reportKpiCards(totalExact: totalExact, totalRounded: totalRounded, billableHrs: billableHrs, daysCount: daysCount)
                }
            }

            // Grouped Summary Breakdown
            VStack(alignment: .leading, spacing: 10) {
                HStack {
                    Text("Breakdown by \(grouping.rawValue)")
                        .font(.system(size: 13, weight: .semibold))
                        .foregroundColor(TimeTheme.textPrimary)
                    Spacer()
                    if isLoading {
                        ProgressView().controlSize(.small)
                    }
                }

                if groupedRows.isEmpty {
                    Text("No matching activity in the selected range.")
                        .font(.system(size: 12))
                        .foregroundColor(TimeTheme.textMuted)
                        .padding(.vertical, 8)
                } else {
                    let denom = max(Int64(1), totalRounded)
                    ForEach(groupedRows) { row in
                        let pct = Int((Double(row.roundedSecs) / Double(denom) * 100.0).rounded())
                        let filled = max(1, Int((Double(pct) / 100.0 * 24.0).rounded()))
                        HStack(spacing: 10) {
                            Text(row.label)
                                .font(.system(size: 12, weight: .medium))
                                .foregroundColor(TimeTheme.textPrimary)
                                .frame(width: 145, alignment: .leading)
                                .lineLimit(1)

                            HStack(spacing: 2) {
                                ForEach(0..<24, id: \.self) { idx in
                                    RoundedRectangle(cornerRadius: 1.5)
                                        .fill(idx < filled ? TimeTheme.gold.opacity(0.85) : Color.white.opacity(0.08))
                                        .frame(height: 10)
                                }
                            }

                            Text("\(pct)%")
                                .font(.system(size: 11, design: .monospaced))
                                .foregroundColor(TimeTheme.textMuted)
                                .frame(width: 38, alignment: .trailing)

                            Text(Formatters.duration(row.roundedSecs))
                                .font(.system(size: 11, weight: .semibold, design: .monospaced))
                                .foregroundColor(TimeTheme.textPrimary)
                                .frame(width: 72, alignment: .trailing)

                            if invoice.enabled {
                                let amt = (Double(row.roundedSecs) / 3600.0) * invoice.hourlyRate
                                Text(Formatters.currency(amt, symbol: invoice.currencySymbol))
                                    .font(.system(size: 11, weight: .semibold, design: .monospaced))
                                    .foregroundColor(TimeTheme.emerald)
                                    .frame(width: 82, alignment: .trailing)
                            }
                        }
                    }
                }
            }
            .padding(16)
            .obsidianPanel(cornerRadius: 14, background: TimeTheme.panel)

            // Itemized Table
            VStack(spacing: 0) {
                HStack {
                    Text("DATE").frame(width: 86, alignment: .leading)
                    Text("SOURCE").frame(width: 56, alignment: .leading)
                    Text("ACTIVITY").frame(maxWidth: .infinity, alignment: .leading)
                    Text("CATEGORY").frame(width: 130, alignment: .leading)
                    Text("DURATION").frame(width: 74, alignment: .trailing)
                    if invoice.enabled {
                        Text("AMOUNT").frame(width: 80, alignment: .trailing)
                    }
                }
                .font(.system(size: 10, weight: .semibold))
                .foregroundColor(TimeTheme.textMuted)
                .padding(.horizontal, 14)
                .padding(.vertical, 10)
                .overlay(Divider().background(TimeTheme.borderHairline), alignment: .bottom)

                if lineItems.isEmpty {
                    Text("No entries match your report filters.")
                        .font(.system(size: 12))
                        .foregroundColor(TimeTheme.textMuted)
                        .padding(20)
                } else {
                    ForEach(lineItems.prefix(150)) { item in
                        HStack {
                            Text(Formatters.shortDate(item.startTs))
                                .font(.system(size: 11, design: .monospaced))
                                .foregroundColor(TimeTheme.textSecondary)
                                .frame(width: 86, alignment: .leading)

                            Text(item.sourceLabel)
                                .font(.system(size: 10, weight: .medium, design: .monospaced))
                                .foregroundColor(item.sourceLabel == "Manual" ? TimeTheme.gold : TimeTheme.textMuted)
                                .frame(width: 56, alignment: .leading)

                            VStack(alignment: .leading, spacing: 1) {
                                Text(item.title)
                                    .font(.system(size: 12, weight: .medium))
                                    .foregroundColor(TimeTheme.textPrimary)
                                    .lineLimit(1)
                                if !item.detail.isEmpty {
                                    Text(item.detail)
                                        .font(.system(size: 10))
                                        .foregroundColor(TimeTheme.textMuted)
                                        .lineLimit(1)
                                }
                            }
                            .frame(maxWidth: .infinity, alignment: .leading)

                            Text(item.categoryName)
                                .font(.system(size: 11))
                                .foregroundColor(TimeTheme.textSecondary)
                                .frame(width: 130, alignment: .leading)
                                .lineLimit(1)

                            Text(Formatters.duration(item.roundedSecs))
                                .font(.system(size: 11, design: .monospaced))
                                .foregroundColor(TimeTheme.textPrimary)
                                .frame(width: 74, alignment: .trailing)

                            if invoice.enabled {
                                let amt = (Double(item.roundedSecs) / 3600.0) * invoice.hourlyRate
                                Text(Formatters.currency(amt, symbol: invoice.currencySymbol))
                                    .font(.system(size: 11, design: .monospaced))
                                    .foregroundColor(TimeTheme.emerald)
                                    .frame(width: 80, alignment: .trailing)
                            }
                        }
                        .padding(.horizontal, 14)
                        .padding(.vertical, 8)
                        .overlay(Divider().background(TimeTheme.borderHairline), alignment: .bottom)
                    }
                }
            }
            .obsidianPanel(cornerRadius: 14, background: TimeTheme.panel)
        }
        .task(id: "\(datePreset.rawValue)-\(Int(customStart.timeIntervalSince1970))-\(Int(customEnd.timeIntervalSince1970))-\(store.isLive)") {
            await loadData()
        }
    }

    private var exportFilename: String {
        let prefix = invoice.enabled ? invoice.invoiceNumber : "time-report"
        return "\(prefix)-\(Formatters.shortDate(activeWindow.from))"
    }

    private func buildCurrentHTML() -> String {
        ReportExporter.buildHTML(
            source: source,
            grouping: grouping,
            rounding: rounding,
            fromTs: activeWindow.from,
            toTs: activeWindow.to,
            groups: groupedRows,
            items: lineItems,
            invoice: invoice
        )
    }

    private func loadData() async {
        isLoading = true
        let w = activeWindow
        let data = await store.fetchReportData(from: w.from, to: w.to)
        fetchedSummary = data.summary
        fetchedTimeline = data.timeline
        fetchedManual = data.manualEntries
        isLoading = false
    }

    @ViewBuilder
    private var secondaryFilterControls: some View {
        Picker("Category", selection: $selectedCategory) {
            Text("All categories").tag("all")
            ForEach(store.categories) { cat in
                Text(cat.name).tag(cat.name)
            }
        }

        Picker("Score", selection: $productivityFilter) {
            ForEach(ProductivityFilter.allCases) { f in
                Text(f.rawValue).tag(f)
            }
        }

        Picker("Group By", selection: $grouping) {
            ForEach(ReportGrouping.allCases) { g in
                Text(g.rawValue).tag(g)
            }
        }

        Picker("Rounding", selection: $rounding) {
            ForEach(RoundingPolicy.allCases) { r in
                Text(r.rawValue).tag(r)
            }
        }

        Toggle("Include AFK", isOn: $includeAfk)
            .toggleStyle(.checkbox)
            .foregroundColor(TimeTheme.textSecondary)
    }

    @ViewBuilder
    private var invoiceFields: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text("Your Name (From / Prepared By)")
                .font(.system(size: 11))
                .foregroundColor(TimeTheme.textSecondary)
            TextField("e.g. Jose Luiz", text: $invoice.issuerName)
                .textFieldStyle(.roundedBorder)
                .onChange(of: invoice.issuerName) { newVal in
                    UserDefaults.standard.set(newVal, forKey: "time_invoice_issuer_name")
                }
        }

        VStack(alignment: .leading, spacing: 4) {
            Text("Client / Bill To")
                .font(.system(size: 11))
                .foregroundColor(TimeTheme.textSecondary)
            TextField("e.g. Acme Corp", text: $invoice.clientName)
                .textFieldStyle(.roundedBorder)
        }

        VStack(alignment: .leading, spacing: 4) {
            Text("Invoice #")
                .font(.system(size: 11))
                .foregroundColor(TimeTheme.textSecondary)
            TextField("INV-001", text: $invoice.invoiceNumber)
                .textFieldStyle(.roundedBorder)
                .font(.system(size: 12, design: .monospaced))
        }

        VStack(alignment: .leading, spacing: 4) {
            Text("Hourly Rate & Currency")
                .font(.system(size: 11))
                .foregroundColor(TimeTheme.textSecondary)
            HStack(spacing: 6) {
                Picker("", selection: $invoice.currencySymbol) {
                    Text("$").tag("$")
                    Text("€").tag("€")
                    Text("R$").tag("R$")
                    Text("£").tag("£")
                }
                .labelsHidden()
                .frame(width: 64)
                TextField("100", value: $invoice.hourlyRate, format: .number)
                    .textFieldStyle(.roundedBorder)
                    .font(.system(size: 12, design: .monospaced))
            }
        }
    }

    @ViewBuilder
    private func reportKpiCards(totalExact: Int64, totalRounded: Int64, billableHrs: Double, daysCount: Int) -> some View {
        ReportKpiCard(title: rounding == .none ? "Total Time" : "Rounded Total", value: Formatters.duration(totalRounded), sub: rounding == .none ? "\(lineItems.count) items" : "Exact: \(Formatters.duration(totalExact))", tone: TimeTheme.gold)
        ReportKpiCard(
            title: invoice.enabled ? "Invoice Amount" : "Productivity Pulse",
            value: invoice.enabled
                ? Formatters.currency(billableHrs * invoice.hourlyRate, symbol: invoice.currencySymbol)
                : String(format: "%.1f", fetchedSummary.productivityPulse),
            sub: invoice.enabled ? String(format: "%.2f hrs @ %@%.0f", billableHrs, invoice.currencySymbol, invoice.hourlyRate) : "Weighted score",
            tone: TimeTheme.emerald
        )
        ReportKpiCard(title: "Filtered Items", value: "\(lineItems.count)", sub: source.rawValue, tone: TimeTheme.blue)
        ReportKpiCard(title: "Daily Average", value: Formatters.duration(totalRounded / Int64(daysCount)), sub: "Across \(daysCount) day(s)", tone: TimeTheme.gold)
    }
}

private struct ReportKpiCard: View {
    let title: String
    let value: String
    let sub: String
    let tone: Color

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(title)
                .font(.system(size: 11))
                .foregroundColor(TimeTheme.textSecondary)
            Text(value)
                .font(.system(size: 20, weight: .semibold, design: .monospaced))
                .foregroundColor(TimeTheme.textPrimary)
            Text(sub)
                .font(.system(size: 10, design: .monospaced))
                .foregroundColor(tone)
        }
        .padding(13)
        .frame(maxWidth: .infinity, alignment: .leading)
        .obsidianPanel(cornerRadius: 10, background: TimeTheme.panel)
    }
}
