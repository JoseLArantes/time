import SwiftUI
import TimeCore

struct FlowCanvasView: View {
    let apps: [AppSummary]
    let categories: [CategorySummary]
    let productivityPulse: Double
    let totalActiveSecs: Int64

    @State private var selectedApp: String?

    private var topApps: [AppSummary] { Array(apps.prefix(5)) }
    private var topCats: [CategorySummary] { Array(categories.prefix(5)) }

    var body: some View {
        ViewThatFits(in: .horizontal) {
            // Wide 3-column layout
            HStack(spacing: 14) {
                inputsColumn
                    .frame(minWidth: 240, maxWidth: 310)

                orbitalCenter
                    .frame(minWidth: 230, maxWidth: .infinity)
                    .frame(height: 260)

                outcomesColumn
                    .frame(minWidth: 250, maxWidth: 310)
            }

            // Compact layout for narrower windows
            VStack(spacing: 16) {
                orbitalCenter
                    .frame(maxWidth: .infinity)
                    .frame(height: 170)

                HStack(alignment: .top, spacing: 14) {
                    inputsColumn
                        .frame(maxWidth: .infinity)
                    outcomesColumn
                        .frame(maxWidth: .infinity)
                }
            }
        }
        .padding(18)
        .background(
            RadialGradient(
                colors: [TimeTheme.gold.opacity(0.09), Color.clear],
                center: .center,
                startRadius: 10,
                endRadius: 320
            )
        )
        .obsidianPanel(cornerRadius: 14, background: TimeTheme.panel)
    }

    private var inputsColumn: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("Inputs")
                    .font(.system(size: 11, weight: .medium))
                    .foregroundColor(TimeTheme.textSecondary)
                Spacer()
                Text("active apps")
                    .font(.system(size: 10, design: .monospaced))
                    .foregroundColor(TimeTheme.textMuted)
            }

            if topApps.isEmpty {
                Text("No application activity in range")
                    .font(.system(size: 12))
                    .foregroundColor(TimeTheme.textMuted)
                    .padding(12)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .obsidianPanel(cornerRadius: 10, background: TimeTheme.card)
            } else {
                ForEach(Array(topApps.enumerated()), id: \.element.id) { idx, app in
                    let isSelected = selectedApp == app.appName
                    let dimmed = selectedApp != nil && !isSelected

                    Button {
                        selectedApp = isSelected ? nil : app.appName
                    } label: {
                        HStack(spacing: 8) {
                            Text(String(app.appName.prefix(1)).uppercased())
                                .font(.system(size: 11, weight: .semibold))
                                .foregroundColor(isSelected ? TimeTheme.gold : TimeTheme.textSecondary)
                                .frame(width: 24, height: 24)
                                .background(Color.white.opacity(0.05))
                                .clipShape(RoundedRectangle(cornerRadius: 6, style: .continuous))
                                .overlay(
                                    RoundedRectangle(cornerRadius: 6, style: .continuous)
                                        .stroke(isSelected ? TimeTheme.borderGold : TimeTheme.borderHairline, lineWidth: 1)
                                )

                            Text(app.appName)
                                .font(.system(size: 12, weight: .medium))
                                .foregroundColor(TimeTheme.textPrimary)
                                .lineLimit(1)

                            Spacer(minLength: 4)

                            MiniSparkline(seed: idx, highlighted: isSelected)
                                .frame(width: 36, height: 14)

                            Text(Formatters.duration(app.durationSecs))
                                .font(.system(size: 11, design: .monospaced))
                                .foregroundColor(TimeTheme.textSecondary)
                                .lineLimit(1)
                                .fixedSize(horizontal: true, vertical: false)
                        }
                        .padding(.horizontal, 10)
                        .padding(.vertical, 8)
                        .background(isSelected ? TimeTheme.cardHover : TimeTheme.card.opacity(0.92))
                        .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: 10, style: .continuous)
                                .stroke(isSelected ? TimeTheme.borderGold : TimeTheme.borderHairline, lineWidth: 1)
                        )
                        .opacity(dimmed ? 0.5 : 1.0)
                    }
                    .buttonStyle(.plain)
                }
            }
        }
    }

    private var orbitalCenter: some View {
        let pulseColor = TimeTheme.pulseColor(pulse: productivityPulse)
        return ZStack {
            Canvas { context, size in
                let center = CGPoint(x: size.width / 2, y: size.height / 2)

                let outerRect = CGRect(x: center.x - 96, y: center.y - 96, width: 192, height: 192)
                context.stroke(
                    Path(ellipseIn: outerRect),
                    with: .color(Color.white.opacity(0.07)),
                    style: StrokeStyle(lineWidth: 1, dash: [3, 5])
                )

                let innerRect = CGRect(x: center.x - 74, y: center.y - 74, width: 148, height: 148)
                context.stroke(
                    Path(ellipseIn: innerRect),
                    with: .color(pulseColor.opacity(0.28)),
                    lineWidth: 1
                )

                if size.width >= 210 {
                    let appCount = max(1, topApps.count)
                    for i in 0..<topApps.count {
                        let app = topApps[i]
                        let y = (size.height / CGFloat(appCount + 1)) * CGFloat(i + 1)
                        let active = selectedApp == nil ? i == 0 : selectedApp == app.appName

                        var path = Path()
                        path.move(to: CGPoint(x: 0, y: y))
                        path.addCurve(
                            to: CGPoint(x: center.x - 62, y: center.y),
                            control1: CGPoint(x: size.width * 0.22, y: y),
                            control2: CGPoint(x: size.width * 0.28, y: center.y)
                        )
                        context.stroke(
                            path,
                            with: .color(active ? TimeTheme.gold.opacity(0.75) : Color.white.opacity(0.14)),
                            lineWidth: active ? 1.8 : 1.0
                        )
                        context.fill(
                            Path(ellipseIn: CGRect(x: 1, y: y - 2, width: 4, height: 4)),
                            with: .color(active ? TimeTheme.gold : Color.white.opacity(0.28))
                        )
                    }

                    let catCount = max(1, topCats.count)
                    for i in 0..<topCats.count {
                        let cat = topCats[i]
                        let y = (size.height / CGFloat(catCount + 1)) * CGFloat(i + 1)
                        let tone = TimeTheme.toneColor(score: cat.productivityScore)
                        let active = i == 0 || cat.productivityScore > 0

                        var path = Path()
                        path.move(to: CGPoint(x: center.x + 62, y: center.y))
                        path.addCurve(
                            to: CGPoint(x: size.width, y: y),
                            control1: CGPoint(x: size.width * 0.72, y: center.y),
                            control2: CGPoint(x: size.width * 0.78, y: y)
                        )
                        context.stroke(
                            path,
                            with: .color(active ? tone.opacity(i == 0 ? 0.72 : 0.35) : Color.white.opacity(0.12)),
                            lineWidth: i == 0 ? 1.8 : 1.0
                        )
                        context.fill(
                            Path(ellipseIn: CGRect(x: size.width - 5, y: y - 2, width: 4, height: 4)),
                            with: .color(tone)
                        )
                    }
                }
            }

            VStack(spacing: 2) {
                Text("\(Int(productivityPulse.rounded()))")
                    .font(.system(size: 28, weight: .bold))
                    .foregroundColor(TimeTheme.textPrimary)
                Text("PULSE")
                    .font(.system(size: 10, weight: .semibold))
                    .tracking(1.5)
                    .foregroundColor(pulseColor)
                Text(Formatters.duration(totalActiveSecs))
                    .font(.system(size: 10, design: .monospaced))
                    .foregroundColor(TimeTheme.textMuted)
                    .padding(.top, 2)
            }
            .frame(width: 128, height: 128)
            .background(
                RadialGradient(
                    colors: [pulseColor.opacity(0.22), TimeTheme.panel.opacity(0.95)],
                    center: .center,
                    startRadius: 4,
                    endRadius: 68
                )
            )
            .clipShape(Circle())
            .overlay(Circle().stroke(pulseColor.opacity(0.36), lineWidth: 1))
            .shadow(color: pulseColor.opacity(0.22), radius: 22)
        }
    }

    private var outcomesColumn: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("Outcomes")
                    .font(.system(size: 11, weight: .medium))
                    .foregroundColor(TimeTheme.textSecondary)
                Spacer()
                Text("by category")
                    .font(.system(size: 10, design: .monospaced))
                    .foregroundColor(TimeTheme.textMuted)
            }

            if topCats.isEmpty {
                Text("No categorized spans yet")
                    .font(.system(size: 12))
                    .foregroundColor(TimeTheme.textMuted)
                    .padding(12)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .obsidianPanel(cornerRadius: 10, background: TimeTheme.card)
            } else {
                let maxSecs = max(1, topCats.map(\.durationSecs).max() ?? 1)
                ForEach(topCats) { cat in
                    let tone = TimeTheme.toneColor(score: cat.productivityScore)
                    let filled = max(1, Int((Double(cat.durationSecs) / Double(maxSecs) * 8.0).rounded()))

                    HStack(spacing: 10) {
                        HStack(alignment: .bottom, spacing: 2) {
                            ForEach(0..<8, id: \.self) { b in
                                RoundedRectangle(cornerRadius: 1)
                                    .fill(b < filled ? tone : Color.white.opacity(0.12))
                                    .frame(width: 2.5, height: CGFloat(6 + b * 2))
                            }
                        }
                        .frame(height: 20, alignment: .bottom)

                        VStack(alignment: .leading, spacing: 1) {
                            Text(cat.categoryName)
                                .font(.system(size: 11))
                                .foregroundColor(TimeTheme.textSecondary)
                                .lineLimit(1)
                            Text(Formatters.duration(cat.durationSecs))
                                .font(.system(size: 13, weight: .semibold, design: .monospaced))
                                .foregroundColor(TimeTheme.textPrimary)
                                .lineLimit(1)
                                .fixedSize(horizontal: true, vertical: false)
                        }

                        Spacer()

                        Text(Formatters.scoreShort(cat.productivityScore))
                            .font(.system(size: 10, weight: .medium, design: .monospaced))
                            .foregroundColor(tone)
                            .padding(.horizontal, 6)
                            .padding(.vertical, 3)
                            .fixedSize(horizontal: true, vertical: false)
                            .background(tone.opacity(0.14))
                            .clipShape(RoundedRectangle(cornerRadius: 4, style: .continuous))
                            .overlay(
                                RoundedRectangle(cornerRadius: 4, style: .continuous)
                                    .stroke(tone.opacity(0.28), lineWidth: 1)
                            )
                    }
                    .padding(.horizontal, 11)
                    .padding(.vertical, 8)
                    .obsidianPanel(cornerRadius: 10, background: TimeTheme.card.opacity(0.92))
                }
            }
        }
    }
}

struct MiniSparkline: View {
    let seed: Int
    let highlighted: Bool

    var body: some View {
        Canvas { context, size in
            let presets: [[CGFloat]] = [
                [0.8, 0.6, 0.7, 0.35, 0.5, 0.25, 0.3, 0.15],
                [0.6, 0.75, 0.5, 0.55, 0.3, 0.4, 0.2, 0.25],
                [0.85, 0.65, 0.8, 0.45, 0.6, 0.4, 0.3, 0.35],
                [0.5, 0.65, 0.45, 0.7, 0.55, 0.35, 0.5, 0.3],
                [0.75, 0.55, 0.7, 0.6, 0.4, 0.55, 0.25, 0.35],
            ]
            let pts = presets[seed % presets.count]
            var path = Path()
            for (idx, val) in pts.enumerated() {
                let x = (CGFloat(idx) / CGFloat(pts.count - 1)) * size.width
                let y = val * size.height
                if idx == 0 {
                    path.move(to: CGPoint(x: x, y: y))
                } else {
                    path.addLine(to: CGPoint(x: x, y: y))
                }
            }
            context.stroke(
                path,
                with: .color(highlighted ? TimeTheme.gold : Color.white.opacity(0.35)),
                style: StrokeStyle(lineWidth: 1.4, lineCap: .round, lineJoin: .round)
            )
        }
    }
}
