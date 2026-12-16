import SwiftUI
import TimeCore

struct ControlPlaneWindow: View {
    @ObservedObject var store: AppStore

    var body: some View {
        HStack(spacing: 0) {
            // Left Sidebar
            VStack(alignment: .leading, spacing: 0) {
                HStack(spacing: 10) {
                    BrandLogoView(height: 20)

                    if !store.sidebarCollapsed {
                        VStack(alignment: .leading, spacing: 1) {
                            Text("TIME")
                                .font(.system(size: 13, weight: .bold))
                                .tracking(3)
                                .foregroundColor(TimeTheme.textPrimary)
                            Text("Control Plane")
                                .font(.system(size: 10))
                                .foregroundColor(TimeTheme.textMuted)
                        }
                    }
                }
                .padding(.horizontal, 14)
                .padding(.top, 18)
                .padding(.bottom, 18)

                VStack(spacing: 4) {
                    ForEach(NavSection.allCases) { section in
                        let active = store.selectedSection == section
                        Button {
                            store.selectedSection = section
                        } label: {
                            HStack(spacing: 10) {
                                Image(systemName: section.icon)
                                    .font(.system(size: 13))
                                    .foregroundColor(active ? TimeTheme.gold : TimeTheme.textSecondary)
                                    .frame(width: 18)

                                if !store.sidebarCollapsed {
                                    Text(section.rawValue)
                                        .font(.system(size: 13, weight: .medium))
                                        .foregroundColor(active ? TimeTheme.textPrimary : TimeTheme.textSecondary)
                                }
                                Spacer()
                            }
                            .padding(.horizontal, 10)
                            .padding(.vertical, 8)
                            .background(active ? TimeTheme.card : Color.clear)
                            .clipShape(RoundedRectangle(cornerRadius: 7, style: .continuous))
                            .overlay(
                                RoundedRectangle(cornerRadius: 7, style: .continuous)
                                    .stroke(active ? TimeTheme.borderSubtle : Color.clear, lineWidth: 1)
                            )
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(.horizontal, 10)

                Spacer()

                if !store.sidebarCollapsed {
                    VStack(alignment: .leading, spacing: 6) {
                        HStack(spacing: 7) {
                            Circle()
                                .fill(store.isLive ? TimeTheme.emerald : TimeTheme.coral)
                                .frame(width: 7, height: 7)
                            Text(store.isLive ? "Live" : "Offline")
                                .font(.system(size: 12, weight: .semibold))
                                .foregroundColor(TimeTheme.textPrimary)
                        }

                        Text(
                            store.isLive
                            ? "Tracking active · macOS"
                            : "Start daemon to record"
                        )
                        .font(.system(size: 11))
                        .foregroundColor(TimeTheme.textSecondary)

                        HStack(spacing: 2) {
                            ForEach(0..<20, id: \.self) { idx in
                                let color: Color = {
                                    if !store.status.tracking { return Color.white.opacity(0.08) }
                                    if !store.hasEffectiveAccessibility && idx == 15 { return TimeTheme.gold.opacity(0.8) }
                                    return idx < 19 ? TimeTheme.emerald.opacity(0.55) : Color.white.opacity(0.08)
                                }()
                                RoundedRectangle(cornerRadius: 1.5)
                                    .fill(color)
                                    .frame(height: 9)
                            }
                        }
                        .padding(.top, 2)
                    }
                    .padding(11)
                    .obsidianPanel(cornerRadius: 10, background: TimeTheme.card)
                    .padding(.horizontal, 10)
                    .padding(.bottom, 8)
                }

                Button {
                    store.sidebarCollapsed.toggle()
                } label: {
                    HStack(spacing: 6) {
                        Image(systemName: store.sidebarCollapsed ? "chevron.right" : "chevron.left")
                        if !store.sidebarCollapsed {
                            Text("Collapse")
                        }
                    }
                    .font(.system(size: 11))
                    .foregroundColor(TimeTheme.textMuted)
                    .padding(.horizontal, 16)
                    .padding(.vertical, 10)
                }
                .buttonStyle(.plain)
            }
            .frame(width: store.sidebarCollapsed ? 64 : 220)
            .background(TimeTheme.rail)
            .overlay(Divider().background(TimeTheme.borderHairline), alignment: .trailing)

            // Main Area
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    // Top Bar (reflows cleanly on narrower windows without wrapping buttons)
                    ViewThatFits(in: .horizontal) {
                        HStack(alignment: .top, spacing: 14) {
                            topBarTitle
                            Spacer(minLength: 12)
                            HStack(spacing: 10) {
                                topBarSearch(width: 170)
                                topBarStatusPill
                                if store.selectedSection != .day {
                                    topBarRangeGroup
                                }
                            }
                            .fixedSize(horizontal: true, vertical: false)
                        }

                        VStack(alignment: .leading, spacing: 10) {
                            HStack(alignment: .top, spacing: 12) {
                                topBarTitle
                                Spacer(minLength: 8)
                                topBarStatusPill
                            }
                            HStack(spacing: 10) {
                                topBarSearch(width: nil)
                                if store.selectedSection != .day {
                                    topBarRangeGroup
                                }
                            }
                        }
                    }

                    // Active View
                    switch store.selectedSection {
                    case .overview:
                        OverviewView(store: store)
                    case .day:
                        DayView(store: store)
                    case .timer:
                        TimerView(store: store)
                    case .timeline:
                        TimelineView(store: store)
                    case .reports:
                        ReportsView(store: store)
                    case .categories:
                        CategoriesView(store: store)
                    case .rules:
                        RulesView(store: store)
                    case .settings:
                        SettingsView(store: store)
                    }
                }
                .padding(22)
            }
            .background(
                RadialGradient(
                    colors: [TimeTheme.gold.opacity(0.06), Color.clear],
                    center: .top,
                    startRadius: 20,
                    endRadius: 500
                )
                .background(TimeTheme.canvas)
            )
        }
        .preferredColorScheme(.dark)
    }

    private var topBarTitle: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(store.selectedSection.eyebrow)
                .font(.system(size: 10, weight: .semibold))
                .tracking(1)
                .foregroundColor(TimeTheme.textMuted)
            Text(store.selectedSection.title)
                .font(.system(size: 22, weight: .semibold))
                .foregroundColor(TimeTheme.textPrimary)
                .lineLimit(1)
            Text(store.selectedSection.subtitle)
                .font(.system(size: 12))
                .foregroundColor(TimeTheme.textSecondary)
                .lineLimit(2)
        }
    }

    private func topBarSearch(width: CGFloat?) -> some View {
        HStack(spacing: 6) {
            Image(systemName: "magnifyingglass")
                .font(.system(size: 11))
                .foregroundColor(TimeTheme.textMuted)
            TextField("Filter apps or titles...", text: $store.searchQuery)
                .textFieldStyle(.plain)
                .font(.system(size: 12))
                .foregroundColor(TimeTheme.textPrimary)
                .frame(minWidth: 120, maxWidth: width ?? .infinity)
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 6)
        .obsidianPanel(cornerRadius: 7, background: TimeTheme.panel)
    }

    private var topBarStatusPill: some View {
        Button {
            store.selectedSection = .settings
        } label: {
            HStack(spacing: 6) {
                Circle()
                    .fill(store.isLive ? TimeTheme.emerald : TimeTheme.coral)
                    .frame(width: 6, height: 6)
                Text(store.isLive ? "LIVE · 127.0.0.1" : "OFFLINE")
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundColor(TimeTheme.textSecondary)
                    .lineLimit(1)
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 6)
            .fixedSize(horizontal: true, vertical: false)
            .obsidianPanel(cornerRadius: 7, background: TimeTheme.panel)
        }
        .buttonStyle(.plain)
    }

    private var topBarRangeGroup: some View {
        HStack(spacing: 2) {
            ForEach(TimeRange.allCases) { r in
                let active = store.selectedRange == r
                Button {
                    store.setRange(r)
                } label: {
                    Text(r.rawValue)
                        .font(.system(size: 11, weight: .medium, design: .monospaced))
                        .foregroundColor(active ? TimeTheme.textPrimary : TimeTheme.textSecondary)
                        .lineLimit(1)
                        .padding(.horizontal, 9)
                        .padding(.vertical, 5)
                        .fixedSize(horizontal: true, vertical: false)
                        .background(active ? TimeTheme.elevated : Color.clear)
                        .clipShape(RoundedRectangle(cornerRadius: 5, style: .continuous))
                }
                .buttonStyle(.plain)
            }
        }
        .padding(2)
        .fixedSize(horizontal: true, vertical: false)
        .obsidianPanel(cornerRadius: 7, background: TimeTheme.panel)
    }
}
