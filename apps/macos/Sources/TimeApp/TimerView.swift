import SwiftUI
import TimeCore

struct TimerView: View {
    @ObservedObject var store: AppStore

    @State private var descriptionText = ""
    @State private var selectedCategoryId: Int64?
    @State private var showManualForm = false
    @State private var manualStartDate = Date().addingTimeInterval(-1800)
    @State private var manualDurationMins = 30

    @State private var editingDescEntryId: Int64?
    @State private var editingDescText = ""
    @State private var timePopoverEntryId: Int64?
    @State private var errorMsg: String?

    private var groupedEntries: [(day: String, totalSecs: Int64, entries: [ManualEntry])] {
        let q = store.searchQuery.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let filtered = store.manualEntries.filter { entry in
            guard entry.endTs != nil else { return false }
            if q.isEmpty { return true }
            return entry.description.lowercased().contains(q)
                || (entry.categoryName?.lowercased().contains(q) ?? false)
        }

        var order: [String] = []
        var groups: [String: [ManualEntry]] = [:]

        for entry in filtered {
            let label = Formatters.daySectionLabel(entry.startTs)
            if groups[label] == nil {
                order.append(label)
            }
            groups[label, default: []].append(entry)
        }

        return order.map { day in
            let items = groups[day] ?? []
            let total = items.reduce(Int64(0)) { $0 + $1.elapsedSecs(at: store.nowEpoch) }
            return (day: day, totalSecs: total, entries: items)
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            // Toggl-style Top Timer Bar
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 10) {
                    if let active = store.activeTimer {
                        Circle()
                            .fill(TimeTheme.emerald)
                            .frame(width: 8, height: 8)

                        if editingDescEntryId == active.id {
                            TextField("What are you working on?", text: $editingDescText)
                                .textFieldStyle(.plain)
                                .font(.system(size: 14, weight: .medium))
                                .foregroundColor(TimeTheme.textPrimary)
                                .onSubmit { commitDescription(active) }
                        } else {
                            Button {
                                editingDescEntryId = active.id
                                editingDescText = active.description
                            } label: {
                                Text(active.description.isEmpty ? "Add description..." : active.description)
                                    .font(.system(size: 14, weight: .medium))
                                    .foregroundColor(active.description.isEmpty ? TimeTheme.textMuted : TimeTheme.textPrimary)
                                    .lineLimit(1)
                            }
                            .buttonStyle(.plain)
                            .help("Click to rename")
                        }

                        categoryMenuPill(for: active)

                        Spacer()

                        Button {
                            timePopoverEntryId = active.id
                        } label: {
                            Text("Started \(Formatters.timeOfDay(active.startTs))")
                                .font(.system(size: 11, design: .monospaced))
                                .foregroundColor(TimeTheme.textSecondary)
                                .padding(.horizontal, 8)
                                .padding(.vertical, 4)
                                .obsidianPanel(cornerRadius: 6, background: TimeTheme.card)
                        }
                        .buttonStyle(.plain)
                        .popover(
                            isPresented: Binding(
                                get: { timePopoverEntryId == active.id },
                                set: { if !$0 { timePopoverEntryId = nil } }
                            ),
                            arrowEdge: .bottom
                        ) {
                            TimeRangePopover(
                                entry: active,
                                isActive: true,
                                nowEpoch: store.nowEpoch,
                                onSave: { newStart, newEnd in
                                    timePopoverEntryId = nil
                                    Task {
                                        errorMsg = nil
                                        do {
                                            try await store.updateManualEntry(
                                                id: active.id,
                                                description: active.description,
                                                categoryId: active.categoryId,
                                                startTs: newStart,
                                                endTs: newEnd
                                            )
                                        } catch {
                                            errorMsg = error.localizedDescription
                                        }
                                    }
                                }
                            )
                        }

                        Text(Formatters.timerClock(active.elapsedSecs(at: store.nowEpoch)))
                            .font(.system(size: 18, weight: .semibold, design: .monospaced))
                            .foregroundColor(TimeTheme.textPrimary)
                            .lineLimit(1)
                            .fixedSize(horizontal: true, vertical: false)

                        Button {
                            Task {
                                errorMsg = nil
                                do { try await store.stopTimer() }
                                catch { errorMsg = error.localizedDescription }
                            }
                        } label: {
                            HStack(spacing: 5) {
                                Image(systemName: "stop.fill")
                                Text("Stop")
                            }
                            .font(.system(size: 12, weight: .semibold))
                            .foregroundColor(.white)
                            .lineLimit(1)
                            .padding(.horizontal, 14)
                            .padding(.vertical, 8)
                            .fixedSize(horizontal: true, vertical: false)
                            .background(TimeTheme.coral)
                            .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
                        }
                        .buttonStyle(.plain)
                    } else {
                        TextField("What are you working on?", text: $descriptionText)
                            .textFieldStyle(.plain)
                            .font(.system(size: 14))
                            .foregroundColor(TimeTheme.textPrimary)
                            .onSubmit { startCurrent() }

                        Picker("Category", selection: $selectedCategoryId) {
                            Text("No category").tag(Optional<Int64>.none)
                            ForEach(store.categories) { cat in
                                Text(cat.name).tag(Optional(cat.id))
                            }
                        }
                        .frame(width: 170)

                        Text("00:00:00")
                            .font(.system(size: 16, weight: .medium, design: .monospaced))
                            .foregroundColor(TimeTheme.textMuted)
                            .lineLimit(1)
                            .fixedSize(horizontal: true, vertical: false)

                        Button {
                            startCurrent()
                        } label: {
                            HStack(spacing: 5) {
                                Image(systemName: "play.fill")
                                Text("Start")
                            }
                            .font(.system(size: 12, weight: .semibold))
                            .foregroundColor(Color(hex: 0x090B0F))
                            .lineLimit(1)
                            .padding(.horizontal, 14)
                            .padding(.vertical, 8)
                            .fixedSize(horizontal: true, vertical: false)
                            .background(TimeTheme.gold)
                            .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
                        }
                        .buttonStyle(.plain)

                        Button {
                            showManualForm.toggle()
                        } label: {
                            HStack(spacing: 4) {
                                Image(systemName: showManualForm ? "chevron.up" : "plus")
                                Text("Manual")
                            }
                            .font(.system(size: 11, weight: .medium))
                            .foregroundColor(TimeTheme.textSecondary)
                            .lineLimit(1)
                            .padding(.horizontal, 10)
                            .padding(.vertical, 8)
                            .fixedSize(horizontal: true, vertical: false)
                            .obsidianPanel(cornerRadius: 8, background: TimeTheme.card)
                        }
                        .buttonStyle(.plain)
                    }
                }

                if showManualForm && store.activeTimer == nil {
                    Divider().background(TimeTheme.borderHairline)
                    HStack(spacing: 12) {
                        DatePicker("Start", selection: $manualStartDate, displayedComponents: [.date, .hourAndMinute])
                            .labelsHidden()
                            .datePickerStyle(.compact)

                        HStack(spacing: 6) {
                            Text("Duration (min)")
                                .font(.system(size: 11))
                                .foregroundColor(TimeTheme.textSecondary)
                            TextField("30", value: $manualDurationMins, format: .number)
                                .textFieldStyle(.roundedBorder)
                                .frame(width: 64)
                                .font(.system(size: 12, design: .monospaced))
                        }

                        Spacer()

                        Button("Log Entry") {
                            Task {
                                errorMsg = nil
                                let startTs = Int64(manualStartDate.timeIntervalSince1970)
                                let endTs = startTs + Int64(max(1, manualDurationMins) * 60)
                                do {
                                    try await store.createManualEntry(
                                        description: descriptionText,
                                        categoryId: selectedCategoryId,
                                        startTs: startTs,
                                        endTs: endTs
                                    )
                                    descriptionText = ""
                                    showManualForm = false
                                } catch {
                                    errorMsg = error.localizedDescription
                                }
                            }
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(TimeTheme.gold)
                    }
                }

                if let errorMsg {
                    Text(errorMsg)
                        .font(.system(size: 11))
                        .foregroundColor(TimeTheme.coral)
                }
            }
            .padding(14)
            .obsidianPanel(cornerRadius: 14, background: TimeTheme.panel)

            // Daily Grouped Entries
            if groupedEntries.isEmpty {
                VStack(spacing: 6) {
                    Text("No manual time entries yet")
                        .font(.system(size: 13, weight: .medium))
                        .foregroundColor(TimeTheme.textPrimary)
                    Text("Type what you're working on above and press Enter or Start — just like Toggl.")
                        .font(.system(size: 12))
                        .foregroundColor(TimeTheme.textMuted)
                }
                .frame(maxWidth: .infinity)
                .padding(34)
                .obsidianPanel(cornerRadius: 14, background: TimeTheme.panel)
            } else {
                ForEach(groupedEntries, id: \.day) { group in
                    VStack(spacing: 0) {
                        HStack {
                            Text(group.day)
                                .font(.system(size: 12, weight: .semibold))
                                .foregroundColor(TimeTheme.textPrimary)
                            Spacer()
                            Text("Total: \(Formatters.duration(group.totalSecs))")
                                .font(.system(size: 11, weight: .medium, design: .monospaced))
                                .foregroundColor(TimeTheme.gold)
                        }
                        .padding(.horizontal, 14)
                        .padding(.vertical, 10)
                        .background(TimeTheme.card.opacity(0.6))
                        .overlay(Divider().background(TimeTheme.borderHairline), alignment: .bottom)

                        ForEach(group.entries) { entry in
                            HStack(spacing: 12) {
                                if editingDescEntryId == entry.id {
                                    TextField("Description", text: $editingDescText)
                                        .textFieldStyle(.plain)
                                        .font(.system(size: 13, weight: .medium))
                                        .foregroundColor(TimeTheme.textPrimary)
                                        .padding(.horizontal, 8)
                                        .padding(.vertical, 4)
                                        .obsidianPanel(cornerRadius: 6, background: TimeTheme.card)
                                        .onSubmit { commitDescription(entry) }

                                    Button("Cancel") { editingDescEntryId = nil }
                                        .buttonStyle(.borderless)
                                        .font(.system(size: 11))
                                } else {
                                    Button {
                                        editingDescEntryId = entry.id
                                        editingDescText = entry.description
                                    } label: {
                                        Text(entry.description.isEmpty ? "Add description..." : entry.description)
                                            .font(.system(size: 13, weight: .medium))
                                            .foregroundColor(entry.description.isEmpty ? TimeTheme.textMuted : TimeTheme.textPrimary)
                                            .lineLimit(1)
                                    }
                                    .buttonStyle(.plain)
                                    .help("Click to rename")
                                }

                                categoryMenuPill(for: entry)

                                Spacer()

                                if let endTs = entry.endTs {
                                    Button {
                                        timePopoverEntryId = entry.id
                                    } label: {
                                        Text("\(Formatters.timeOfDay(entry.startTs)) – \(Formatters.timeOfDay(endTs))")
                                            .font(.system(size: 11, design: .monospaced))
                                            .foregroundColor(TimeTheme.textSecondary)
                                            .lineLimit(1)
                                            .padding(.horizontal, 8)
                                            .padding(.vertical, 4)
                                            .fixedSize(horizontal: true, vertical: false)
                                            .obsidianPanel(cornerRadius: 6, background: TimeTheme.card)
                                    }
                                    .buttonStyle(.plain)
                                    .help("Click to edit time & date")
                                    .popover(
                                        isPresented: Binding(
                                            get: { timePopoverEntryId == entry.id },
                                            set: { if !$0 { timePopoverEntryId = nil } }
                                        ),
                                        arrowEdge: .bottom
                                    ) {
                                        TimeRangePopover(
                                            entry: entry,
                                            isActive: false,
                                            nowEpoch: store.nowEpoch,
                                            onSave: { newStart, newEnd in
                                                timePopoverEntryId = nil
                                                Task {
                                                    errorMsg = nil
                                                    do {
                                                        try await store.updateManualEntry(
                                                            id: entry.id,
                                                            description: entry.description,
                                                            categoryId: entry.categoryId,
                                                            startTs: newStart,
                                                            endTs: newEnd
                                                        )
                                                    } catch {
                                                        errorMsg = error.localizedDescription
                                                    }
                                                }
                                            }
                                        )
                                    }
                                }

                                Text(Formatters.timerClock(entry.elapsedSecs(at: store.nowEpoch)))
                                    .font(.system(size: 12, weight: .semibold, design: .monospaced))
                                    .foregroundColor(TimeTheme.textPrimary)
                                    .lineLimit(1)
                                    .fixedSize(horizontal: true, vertical: false)
                                    .frame(width: 66, alignment: .trailing)

                                Button {
                                    Task {
                                        errorMsg = nil
                                        do { try await store.continueEntry(entry) }
                                        catch { errorMsg = error.localizedDescription }
                                    }
                                } label: {
                                    Image(systemName: "play.fill")
                                        .font(.system(size: 11))
                                        .foregroundColor(TimeTheme.gold)
                                        .padding(6)
                                        .obsidianPanel(cornerRadius: 6, background: TimeTheme.card)
                                }
                                .buttonStyle(.plain)
                                .help("Continue this entry")

                                Button(role: .destructive) {
                                    Task {
                                        try? await store.deleteManualEntry(id: entry.id)
                                    }
                                } label: {
                                    Image(systemName: "trash")
                                        .font(.system(size: 11))
                                        .foregroundColor(TimeTheme.textMuted)
                                }
                                .buttonStyle(.borderless)
                            }
                            .padding(.horizontal, 14)
                            .padding(.vertical, 10)
                            .overlay(Divider().background(TimeTheme.borderHairline), alignment: .bottom)
                        }
                    }
                    .obsidianPanel(cornerRadius: 14, background: TimeTheme.panel)
                }
            }
        }
    }

    @ViewBuilder
    private func categoryMenuPill(for entry: ManualEntry) -> some View {
        Menu {
            Button("No category") {
                Task {
                    try? await store.updateManualEntry(
                        id: entry.id,
                        description: entry.description,
                        categoryId: nil
                    )
                }
            }
            Divider()
            ForEach(store.categories) { cat in
                Button(cat.name) {
                    Task {
                        try? await store.updateManualEntry(
                            id: entry.id,
                            description: entry.description,
                            categoryId: cat.id
                        )
                    }
                }
            }
        } label: {
            HStack(spacing: 4) {
                Text(entry.categoryName ?? "+ Category")
                    .font(.system(size: 10, weight: .medium))
                    .foregroundColor(entry.categoryName != nil ? TimeTheme.gold : TimeTheme.textMuted)
            }
            .lineLimit(1)
            .padding(.horizontal, 7)
            .padding(.vertical, 3)
            .fixedSize(horizontal: true, vertical: false)
            .background(entry.categoryName != nil ? TimeTheme.gold.opacity(0.12) : Color.white.opacity(0.04))
            .clipShape(RoundedRectangle(cornerRadius: 4, style: .continuous))
        }
        .menuStyle(.borderlessButton)
        .fixedSize(horizontal: true, vertical: false)
    }

    private func startCurrent() {
        Task {
            errorMsg = nil
            do {
                try await store.startTimer(description: descriptionText, categoryId: selectedCategoryId)
                descriptionText = ""
            } catch {
                errorMsg = error.localizedDescription
            }
        }
    }

    private func commitDescription(_ entry: ManualEntry) {
        let nextDesc = editingDescText
        editingDescEntryId = nil
        Task {
            try? await store.updateManualEntry(
                id: entry.id,
                description: nextDesc,
                categoryId: entry.categoryId
            )
        }
    }
}

private struct TimeRangePopover: View {
    let entry: ManualEntry
    let isActive: Bool
    let nowEpoch: Int64
    let onSave: (Int64, Int64?) -> Void

    @State private var selectedDate: Date
    @State private var startText: String
    @State private var endText: String
    @State private var validationError: String?

    init(entry: ManualEntry, isActive: Bool, nowEpoch: Int64, onSave: @escaping (Int64, Int64?) -> Void) {
        self.entry = entry
        self.isActive = isActive
        self.nowEpoch = nowEpoch
        self.onSave = onSave

        _selectedDate = State(initialValue: Date(timeIntervalSince1970: TimeInterval(entry.startTs)))
        _startText = State(initialValue: Formatters.timeOfDay(entry.startTs))
        _endText = State(initialValue: Formatters.timeOfDay(entry.endTs ?? nowEpoch))
    }

    private var parsedStartTs: Int64? {
        combine(date: selectedDate, hhmm: startText)
    }

    private var parsedEndTs: Int64? {
        isActive ? nil : combine(date: selectedDate, hhmm: endText)
    }

    private var previewDurationSecs: Int64? {
        guard let s = parsedStartTs else { return nil }
        let e = parsedEndTs ?? nowEpoch
        return e >= s ? (e - s) : nil
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            // Side-by-side START / END inputs (Toggl-style)
            HStack(spacing: 10) {
                VStack(alignment: .leading, spacing: 4) {
                    Text("START")
                        .font(.system(size: 9, weight: .semibold))
                        .tracking(1)
                        .foregroundColor(TimeTheme.textMuted)
                    TextField("HH:mm", text: $startText)
                        .textFieldStyle(.plain)
                        .font(.system(size: 14, weight: .semibold, design: .monospaced))
                        .foregroundColor(TimeTheme.textPrimary)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 7)
                        .obsidianPanel(cornerRadius: 7, background: TimeTheme.card)
                        .onSubmit { submit() }
                }

                if !isActive {
                    Image(systemName: "arrow.right")
                        .font(.system(size: 11))
                        .foregroundColor(TimeTheme.textMuted)
                        .padding(.top, 14)

                    VStack(alignment: .leading, spacing: 4) {
                        Text("END")
                            .font(.system(size: 9, weight: .semibold))
                            .tracking(1)
                            .foregroundColor(TimeTheme.textMuted)
                        TextField("HH:mm", text: $endText)
                            .textFieldStyle(.plain)
                            .font(.system(size: 14, weight: .semibold, design: .monospaced))
                            .foregroundColor(TimeTheme.textPrimary)
                            .padding(.horizontal, 10)
                            .padding(.vertical, 7)
                            .obsidianPanel(cornerRadius: 7, background: TimeTheme.card)
                            .onSubmit { submit() }
                    }
                }
            }

            // Quick nudge chips
            HStack(spacing: 6) {
                nudgeChip("-15m") { nudge(minutes: -15) }
                nudgeChip("-5m") { nudge(minutes: -5) }
                nudgeChip("+5m") { nudge(minutes: 5) }
                nudgeChip("+15m") { nudge(minutes: 15) }
                Spacer()
                nudgeChip(isActive ? "Now" : "End = Now") {
                    let nowStr = Formatters.timeOfDay(Int64(Date().timeIntervalSince1970))
                    if isActive {
                        startText = nowStr
                    } else {
                        endText = nowStr
                    }
                }
            }

            Divider().background(TimeTheme.borderHairline)

            // Graphical calendar for 1-click date switching
            DatePicker("", selection: $selectedDate, displayedComponents: [.date])
                .datePickerStyle(.graphical)
                .labelsHidden()

            if let validationError {
                Text(validationError)
                    .font(.system(size: 11))
                    .foregroundColor(TimeTheme.coral)
            }

            Divider().background(TimeTheme.borderHairline)

            HStack {
                if let dur = previewDurationSecs {
                    Text(Formatters.timerClock(dur))
                        .font(.system(size: 13, weight: .semibold, design: .monospaced))
                        .foregroundColor(TimeTheme.gold)
                } else {
                    Text("Invalid range")
                        .font(.system(size: 11))
                        .foregroundColor(TimeTheme.coral)
                }

                Spacer()

                Button("Save") { submit() }
                    .buttonStyle(.borderedProminent)
                    .tint(TimeTheme.gold)
            }
        }
        .padding(14)
        .frame(width: 288)
        .background(TimeTheme.panel)
        .preferredColorScheme(.dark)
    }

    private func nudgeChip(_ label: String, action: @escaping () -> Void) -> some View {
        Button(label, action: action)
            .buttonStyle(.plain)
            .font(.system(size: 10, weight: .medium, design: .monospaced))
            .foregroundColor(TimeTheme.textSecondary)
            .padding(.horizontal, 7)
            .padding(.vertical, 4)
            .obsidianPanel(cornerRadius: 5, background: TimeTheme.card)
    }

    private func nudge(minutes: Int) {
        if isActive {
            if let s = parsedStartTs {
                startText = Formatters.timeOfDay(s + Int64(minutes * 60))
            }
        } else if let e = parsedEndTs {
            endText = Formatters.timeOfDay(e + Int64(minutes * 60))
        }
    }

    private func combine(date: Date, hhmm: String) -> Int64? {
        let cleaned = hhmm.trimmingCharacters(in: .whitespacesAndNewlines)
        let hour: Int
        let minute: Int

        if cleaned.contains(":") {
            let parts = cleaned.split(separator: ":")
            guard parts.count == 2,
                  let h = Int(parts[0]),
                  let m = Int(parts[1]),
                  (0...23).contains(h),
                  (0...59).contains(m) else {
                return nil
            }
            hour = h
            minute = m
        } else if cleaned.count == 4, let all = Int(cleaned) {
            let h = all / 100
            let m = all % 100
            guard (0...23).contains(h), (0...59).contains(m) else { return nil }
            hour = h
            minute = m
        } else {
            return nil
        }

        let cal = Calendar.current
        var comps = cal.dateComponents([.year, .month, .day], from: date)
        comps.hour = hour
        comps.minute = minute
        comps.second = 0
        guard let merged = cal.date(from: comps) else { return nil }
        return Int64(merged.timeIntervalSince1970)
    }

    private func submit() {
        guard let s = parsedStartTs else {
            validationError = "Enter start as HH:mm (e.g. 09:30)."
            return
        }
        if isActive {
            validationError = nil
            onSave(s, nil)
            return
        }
        guard let e = parsedEndTs else {
            validationError = "Enter end as HH:mm (e.g. 10:15)."
            return
        }
        guard e >= s else {
            validationError = "End time must be after start time."
            return
        }
        validationError = nil
        onSave(s, e)
    }
}
