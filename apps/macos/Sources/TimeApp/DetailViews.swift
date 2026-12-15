import SwiftUI
import TimeCore

struct TimelineView: View {
    @ObservedObject var store: AppStore
    @State private var selectedCategory: String = "all"
    @State private var showAfk: Bool = true

    private var filtered: [TimelineEntry] {
        SpanQueryFilter.filterTimeline(
            store.timeline,
            selectedCategory: selectedCategory,
            showAfk: showAfk,
            searchQuery: store.searchQuery
        )
    }

    var body: some View {
        VStack(spacing: 14) {
            VStack(spacing: 10) {
                HStack {
                    Picker("Category", selection: $selectedCategory) {
                        Text("All categories").tag("all")
                        ForEach(store.categories) { cat in
                            Text(cat.name).tag(cat.name)
                        }
                    }
                    .frame(width: 190)

                    Toggle("Include AFK / Locked", isOn: $showAfk)
                        .toggleStyle(.checkbox)
                        .foregroundColor(TimeTheme.textSecondary)

                    Spacer()

                    Button("Export JSON") {
                        Task { await store.exportWithSavePanel(format: "json") }
                    }
                    .buttonStyle(.bordered)

                    Button("Export CSV") {
                        Task { await store.exportWithSavePanel(format: "csv") }
                    }
                    .buttonStyle(.bordered)
                }

                // Proportional stacked bar
                GeometryReader { geo in
                    let total = max(Int64(1), filtered.reduce(0) { $0 + $1.durationSecs })
                    HStack(spacing: 1) {
                        ForEach(filtered.prefix(40)) { item in
                            let w = max(2, geo.size.width * (CGFloat(item.durationSecs) / CGFloat(total)))
                            let color = item.isAfk ? Color.white.opacity(0.14) : TimeTheme.toneColor(score: item.productivityScore)
                            Rectangle()
                                .fill(color.opacity(0.85))
                                .frame(width: w)
                        }
                    }
                }
                .frame(height: 10)
                .clipShape(RoundedRectangle(cornerRadius: 5, style: .continuous))
            }
            .padding(14)
            .obsidianPanel(cornerRadius: 14, background: TimeTheme.panel)

            // Span list
            VStack(spacing: 0) {
                HStack {
                    Text("WINDOW").frame(width: 115, alignment: .leading)
                    Text("APPLICATION").frame(width: 140, alignment: .leading)
                    Text("TITLE / CONTEXT").frame(maxWidth: .infinity, alignment: .leading)
                    Text("CATEGORY").frame(width: 120, alignment: .leading)
                    Text("SCORE").frame(width: 55, alignment: .center)
                    Text("DURATION").frame(width: 80, alignment: .trailing)
                }
                .font(.system(size: 10, weight: .semibold))
                .foregroundColor(TimeTheme.textMuted)
                .padding(.horizontal, 14)
                .padding(.vertical, 10)
                .overlay(Divider().background(TimeTheme.borderHairline), alignment: .bottom)

                if filtered.isEmpty {
                    Text(store.isLive ? "No activity spans match the current filters." : "Start the daemon to view recorded activity spans.")
                        .font(.system(size: 12))
                        .foregroundColor(TimeTheme.textMuted)
                        .padding(20)
                        .frame(maxWidth: .infinity)
                } else {
                    ForEach(filtered) { item in
                    let tone = TimeTheme.toneColor(score: item.productivityScore)
                    HStack {
                        Text("\(Formatters.timeOfDay(item.startTs)) – \(Formatters.timeOfDay(item.endTs))")
                            .font(.system(size: 11, design: .monospaced))
                            .foregroundColor(TimeTheme.textSecondary)
                            .frame(width: 115, alignment: .leading)

                        Text(item.appName)
                            .font(.system(size: 12, weight: .medium))
                            .foregroundColor(TimeTheme.textPrimary)
                            .frame(width: 140, alignment: .leading)
                            .lineLimit(1)

                        Group {
                            if let title = item.windowTitle {
                                Text(title)
                                    .foregroundColor(TimeTheme.textSecondary)
                            } else if item.isAfk {
                                Text("—")
                                    .foregroundColor(TimeTheme.textMuted)
                            } else {
                                Text("—")
                                    .foregroundColor(TimeTheme.textMuted)
                            }
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .lineLimit(1)

                        Text(item.categoryName)
                            .font(.system(size: 12))
                            .foregroundColor(TimeTheme.textPrimary)
                            .frame(width: 120, alignment: .leading)

                        Text(Formatters.scoreShort(item.productivityScore))
                            .font(.system(size: 10, design: .monospaced))
                            .foregroundColor(tone)
                            .padding(.horizontal, 6)
                            .padding(.vertical, 2)
                            .background(tone.opacity(0.14))
                            .clipShape(RoundedRectangle(cornerRadius: 4))
                            .frame(width: 55, alignment: .center)

                        Text(Formatters.duration(item.durationSecs))
                            .font(.system(size: 11, design: .monospaced))
                            .foregroundColor(TimeTheme.textPrimary)
                            .frame(width: 80, alignment: .trailing)
                    }
                    .padding(.horizontal, 14)
                    .padding(.vertical, 9)
                    .overlay(Divider().background(TimeTheme.borderHairline), alignment: .bottom)
                }
                }
            }
            .obsidianPanel(cornerRadius: 14, background: TimeTheme.panel)
        }
    }
}

struct CategoriesView: View {
    @ObservedObject var store: AppStore
    @State private var name = ""
    @State private var score = 2
    @State private var errorMsg: String?

    var body: some View {
        VStack(spacing: 14) {
            VStack(alignment: .leading, spacing: 10) {
                Text("Create Category")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundColor(TimeTheme.textPrimary)

                HStack(spacing: 10) {
                    TextField("Category name (e.g. Deep Research)", text: $name)
                        .textFieldStyle(.roundedBorder)

                    Picker("Score", selection: $score) {
                        Text("+2 Very Productive").tag(2)
                        Text("+1 Productive").tag(1)
                        Text("0 Neutral").tag(0)
                        Text("-1 Distracting").tag(-1)
                        Text("-2 Very Distracting").tag(-2)
                    }
                    .frame(width: 190)

                    Button("Add Category") {
                        Task {
                            guard !name.trimmingCharacters(in: .whitespaces).isEmpty else {
                                errorMsg = "Category name is required."
                                return
                            }
                            errorMsg = nil
                            do {
                                try await store.createCategory(name: name.trimmingCharacters(in: .whitespaces), score: score, color: "#E8B86D")
                                name = ""
                            } catch {
                                errorMsg = error.localizedDescription
                            }
                        }
                    }
                    .buttonStyle(.borderedProminent)
                    .tint(TimeTheme.gold)
                }

                if let errorMsg {
                    Text(errorMsg).font(.system(size: 11)).foregroundColor(TimeTheme.coral)
                }
            }
            .padding(16)
            .obsidianPanel(cornerRadius: 14, background: TimeTheme.panel)

            VStack(spacing: 0) {
                ForEach(store.categories) { cat in
                    HStack(spacing: 12) {
                        Text(cat.name)
                            .font(.system(size: 13, weight: .medium))
                            .foregroundColor(TimeTheme.textPrimary)
                        Spacer()

                        HStack(spacing: 4) {
                            ForEach([-2, -1, 0, 1, 2], id: \.self) { level in
                                let isSelected = cat.productivityScore == level
                                let levelTone = TimeTheme.toneColor(score: level)
                                Button {
                                    guard !isSelected else { return }
                                    Task {
                                        errorMsg = nil
                                        do {
                                            try await store.updateCategory(cat, score: level)
                                        } catch {
                                            errorMsg = error.localizedDescription
                                        }
                                    }
                                } label: {
                                    Text(Formatters.scoreShort(level))
                                        .font(.system(size: 11, weight: isSelected ? .semibold : .regular, design: .monospaced))
                                        .foregroundColor(isSelected ? levelTone : TimeTheme.textMuted)
                                        .frame(width: 28, height: 22)
                                        .background(isSelected ? levelTone.opacity(0.18) : TimeTheme.card)
                                        .clipShape(RoundedRectangle(cornerRadius: 5, style: .continuous))
                                        .overlay(
                                            RoundedRectangle(cornerRadius: 5, style: .continuous)
                                                .stroke(isSelected ? levelTone.opacity(0.45) : TimeTheme.borderHairline, lineWidth: 1)
                                        )
                                }
                                .buttonStyle(.plain)
                                .help(scoreTooltip(level))
                            }
                        }

                        Button(role: .destructive) {
                            Task { try? await store.deleteCategory(id: cat.id) }
                        } label: {
                            Image(systemName: "trash")
                        }
                        .buttonStyle(.borderless)
                        .padding(.leading, 8)
                    }
                    .padding(.horizontal, 14)
                    .padding(.vertical, 10)
                    .overlay(Divider().background(TimeTheme.borderHairline), alignment: .bottom)
                }
            }
            .obsidianPanel(cornerRadius: 14, background: TimeTheme.panel)
        }
    }

    private func scoreTooltip(_ score: Int) -> String {
        switch score {
        case 2: return "+2 Very Productive"
        case 1: return "+1 Productive"
        case 0: return "0 Neutral"
        case -1: return "-1 Distracting"
        case -2: return "-2 Very Distracting"
        default: return "\(score)"
        }
    }
}

struct RulesView: View {
    @ObservedObject var store: AppStore
    @State private var tab = 0
    @State private var selectedCatId: Int64 = 1
    @State private var priority = 50
    @State private var catField: MatchField = .appName
    @State private var catType: MatchType = .contains
    @State private var catPattern = ""

    @State private var privAction: PrivacyAction = .redactTitle
    @State private var privField: MatchField = .windowTitle
    @State private var privType: MatchType = .contains
    @State private var privPattern = ""
    @State private var errorMsg: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Picker("", selection: $tab) {
                Text("Categorization Rules (\(store.categorizationRules.count))").tag(0)
                Text("Privacy Rules (\(store.privacyRules.count))").tag(1)
            }
            .pickerStyle(.segmented)
            .frame(width: 420)

            if tab == 0 {
                VStack(alignment: .leading, spacing: 10) {
                    Text("Add Categorization Rule")
                        .font(.system(size: 13, weight: .semibold))
                        .foregroundColor(TimeTheme.textPrimary)

                    HStack(spacing: 8) {
                        Picker("Category", selection: $selectedCatId) {
                            ForEach(store.categories) { cat in
                                Text(cat.name).tag(cat.id)
                            }
                        }
                        .frame(width: 140)

                        Picker("Field", selection: $catField) {
                            ForEach(MatchField.allCases) { f in
                                Text(f.rawValue).tag(f)
                            }
                        }
                        .frame(width: 130)

                        Picker("Match", selection: $catType) {
                            ForEach(MatchType.allCases) { t in
                                Text(t.rawValue).tag(t)
                            }
                        }
                        .frame(width: 110)

                        TextField("Pattern", text: $catPattern)
                            .textFieldStyle(.roundedBorder)

                        Button("Add Rule") {
                            Task {
                                guard !catPattern.trimmingCharacters(in: .whitespaces).isEmpty else {
                                    errorMsg = "Pattern is required."
                                    return
                                }
                                errorMsg = nil
                                do {
                                    try await store.createCategorizationRule(
                                        NewCategorizationRule(
                                            categoryId: selectedCatId,
                                            priority: priority,
                                            matchField: catField,
                                            matchType: catType,
                                            pattern: catPattern.trimmingCharacters(in: .whitespaces)
                                        )
                                    )
                                    catPattern = ""
                                } catch {
                                    errorMsg = error.localizedDescription
                                }
                            }
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(TimeTheme.gold)
                    }
                    if let errorMsg {
                        Text(errorMsg).font(.system(size: 11)).foregroundColor(TimeTheme.coral)
                    }
                }
                .padding(16)
                .obsidianPanel(cornerRadius: 14, background: TimeTheme.panel)

                VStack(spacing: 0) {
                    ForEach(store.categorizationRules) { rule in
                        let catName = store.categories.first { $0.id == rule.categoryId }?.name ?? "#\(rule.categoryId)"
                        HStack {
                            Text("P\(rule.priority)")
                                .font(.system(size: 11, design: .monospaced))
                                .foregroundColor(TimeTheme.gold)
                                .frame(width: 44, alignment: .leading)
                            Text(catName)
                                .font(.system(size: 12, weight: .medium))
                                .frame(width: 130, alignment: .leading)
                            Text(rule.matchField.rawValue)
                                .font(.system(size: 11, design: .monospaced))
                                .foregroundColor(TimeTheme.textSecondary)
                                .frame(width: 110, alignment: .leading)
                            Text(rule.matchType.rawValue)
                                .font(.system(size: 11, design: .monospaced))
                                .foregroundColor(TimeTheme.textMuted)
                                .frame(width: 80, alignment: .leading)
                            Text(rule.pattern)
                                .font(.system(size: 12, design: .monospaced))
                                .frame(maxWidth: .infinity, alignment: .leading)
                            Button(role: .destructive) {
                                Task { try? await store.deleteCategorizationRule(id: rule.id) }
                            } label: {
                                Image(systemName: "trash")
                            }
                            .buttonStyle(.borderless)
                        }
                        .padding(.horizontal, 14)
                        .padding(.vertical, 9)
                        .overlay(Divider().background(TimeTheme.borderHairline), alignment: .bottom)
                    }
                }
                .obsidianPanel(cornerRadius: 14, background: TimeTheme.panel)
            } else {
                VStack(alignment: .leading, spacing: 10) {
                    Text("Add Privacy Rule (evaluated before persistence)")
                        .font(.system(size: 13, weight: .semibold))
                        .foregroundColor(TimeTheme.textPrimary)

                    HStack(spacing: 8) {
                        Picker("Action", selection: $privAction) {
                            ForEach(PrivacyAction.allCases) { a in
                                Text(a.rawValue).tag(a)
                            }
                        }
                        .frame(width: 130)

                        Picker("Field", selection: $privField) {
                            Text("window_title").tag(MatchField.windowTitle)
                            Text("app_name").tag(MatchField.appName)
                            Text("bundle_id").tag(MatchField.bundleId)
                        }
                        .frame(width: 130)

                        Picker("Match", selection: $privType) {
                            ForEach(MatchType.allCases) { t in
                                Text(t.rawValue).tag(t)
                            }
                        }
                        .frame(width: 110)

                        TextField("Pattern", text: $privPattern)
                            .textFieldStyle(.roundedBorder)

                        Button("Add Privacy Rule") {
                            Task {
                                guard !privPattern.trimmingCharacters(in: .whitespaces).isEmpty else {
                                    errorMsg = "Pattern is required."
                                    return
                                }
                                errorMsg = nil
                                do {
                                    try await store.createPrivacyRule(
                                        NewPrivacyRule(
                                            action: privAction,
                                            matchField: privField,
                                            matchType: privType,
                                            pattern: privPattern.trimmingCharacters(in: .whitespaces)
                                        )
                                    )
                                    privPattern = ""
                                } catch {
                                    errorMsg = error.localizedDescription
                                }
                            }
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(TimeTheme.gold)
                    }
                    if let errorMsg {
                        Text(errorMsg).font(.system(size: 11)).foregroundColor(TimeTheme.coral)
                    }
                }
                .padding(16)
                .obsidianPanel(cornerRadius: 14, background: TimeTheme.panel)

                VStack(spacing: 0) {
                    ForEach(store.privacyRules) { rule in
                        HStack {
                            Text(rule.action.rawValue)
                                .font(.system(size: 11, design: .monospaced))
                                .foregroundColor(rule.action == .ignore ? TimeTheme.coral : TimeTheme.gold)
                                .frame(width: 110, alignment: .leading)
                            Text(rule.matchField.rawValue)
                                .font(.system(size: 11, design: .monospaced))
                                .foregroundColor(TimeTheme.textSecondary)
                                .frame(width: 110, alignment: .leading)
                            Text(rule.matchType.rawValue)
                                .font(.system(size: 11, design: .monospaced))
                                .foregroundColor(TimeTheme.textMuted)
                                .frame(width: 80, alignment: .leading)
                            Text(rule.pattern)
                                .font(.system(size: 12, design: .monospaced))
                                .frame(maxWidth: .infinity, alignment: .leading)
                            Button(role: .destructive) {
                                Task { try? await store.deletePrivacyRule(id: rule.id) }
                            } label: {
                                Image(systemName: "trash")
                            }
                            .buttonStyle(.borderless)
                        }
                        .padding(.horizontal, 14)
                        .padding(.vertical, 9)
                        .overlay(Divider().background(TimeTheme.borderHairline), alignment: .bottom)
                    }
                }
                .obsidianPanel(cornerRadius: 14, background: TimeTheme.panel)
            }
        }
    }
}

struct SettingsView: View {
    @ObservedObject var store: AppStore
    @State private var urlInput = ""
    @State private var tokenInput = ""
    @State private var feedback: String?

    var body: some View {
        VStack(spacing: 14) {
            VStack(alignment: .leading, spacing: 12) {
                Text("Daemon Lifecycle & Connection")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundColor(TimeTheme.textPrimary)

                HStack(spacing: 12) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Daemon URL")
                            .font(.system(size: 11))
                            .foregroundColor(TimeTheme.textSecondary)
                        TextField("http://127.0.0.1:5600", text: $urlInput)
                            .textFieldStyle(.roundedBorder)
                            .font(.system(size: 12, design: .monospaced))
                    }

                    VStack(alignment: .leading, spacing: 4) {
                        Text("Bearer Token (auto-read from ~/Library/Application Support/time/api_token)")
                            .font(.system(size: 11))
                            .foregroundColor(TimeTheme.textSecondary)
                        SecureField("Paste api_token", text: $tokenInput)
                            .textFieldStyle(.roundedBorder)
                            .font(.system(size: 12, design: .monospaced))
                    }
                }

                HStack(spacing: 10) {
                    Button("Save & Test Connection") {
                        Task {
                            let ok = await store.saveConnection(
                                url: urlInput.trimmingCharacters(in: .whitespacesAndNewlines),
                                token: tokenInput.trimmingCharacters(in: .whitespacesAndNewlines)
                            )
                            feedback = ok
                                ? "Connected to local Time daemon."
                                : (store.connectionError ?? "Could not reach daemon.")
                        }
                    }
                    .buttonStyle(.borderedProminent)
                    .tint(TimeTheme.gold)

                    Button(store.isLive ? "Stop Daemon" : "Start Bundled Daemon") {
                        Task {
                            if store.isLive {
                                await store.stopDaemon()
                            } else {
                                await store.startDaemon()
                            }
                        }
                    }
                    .buttonStyle(.bordered)

                    if let feedback {
                        Text(feedback)
                            .font(.system(size: 12))
                            .foregroundColor(TimeTheme.textSecondary)
                    } else if let msg = store.daemonActionMessage {
                        Text(msg)
                            .font(.system(size: 12))
                            .foregroundColor(TimeTheme.textSecondary)
                    }
                }
            }
            .padding(16)
            .obsidianPanel(cornerRadius: 14, background: TimeTheme.panel)

            VStack(alignment: .leading, spacing: 10) {
                Text("Diagnostics & Export")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundColor(TimeTheme.textPrimary)

                ViewThatFits(in: .horizontal) {
                    LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 12), count: 4), spacing: 12) {
                        DiagCard(label: "Daemon", value: store.isLive ? "Live (127.0.0.1)" : "Offline")
                        DiagCard(label: "Accessibility", value: store.hasEffectiveAccessibility ? "Granted" : "App-only fallback")
                        DiagCard(label: "Last Sample", value: Formatters.relativeAge(store.status.lastSampleTs))
                        DiagCard(label: "Uptime", value: Formatters.duration(store.status.uptimeSecs))
                    }
                    .frame(minWidth: 720)

                    LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 12), count: 2), spacing: 12) {
                        DiagCard(label: "Daemon", value: store.isLive ? "Live (127.0.0.1)" : "Offline")
                        DiagCard(label: "Accessibility", value: store.hasEffectiveAccessibility ? "Granted" : "App-only fallback")
                        DiagCard(label: "Last Sample", value: Formatters.relativeAge(store.status.lastSampleTs))
                        DiagCard(label: "Uptime", value: Formatters.duration(store.status.uptimeSecs))
                    }
                }

                HStack(spacing: 10) {
                    Button("Export JSON") {
                        Task { await store.exportWithSavePanel(format: "json") }
                    }
                    .buttonStyle(.bordered)

                    Button("Export CSV") {
                        Task { await store.exportWithSavePanel(format: "csv") }
                    }
                    .buttonStyle(.bordered)

                    if !store.hasEffectiveAccessibility {
                        Button("Open Accessibility Settings") {
                            MacPermissions.openAccessibilitySettings()
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(TimeTheme.gold)
                    }
                }
            }
            .padding(16)
            .obsidianPanel(cornerRadius: 14, background: TimeTheme.panel)
        }
        .onAppear {
            urlInput = store.apiURL
            tokenInput = store.apiToken
        }
    }
}

private struct DiagCard: View {
    let label: String
    let value: String

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(label)
                .font(.system(size: 11))
                .foregroundColor(TimeTheme.textSecondary)
            Text(value)
                .font(.system(size: 14, weight: .semibold, design: .monospaced))
                .foregroundColor(TimeTheme.textPrimary)
        }
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .obsidianPanel(cornerRadius: 10, background: TimeTheme.card)
    }
}
