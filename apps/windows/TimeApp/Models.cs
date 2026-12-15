using System.Text.Json.Serialization;

namespace TimeApp;

public sealed class StatusSnapshot
{
    [JsonPropertyName("tracking")]
    public bool Tracking { get; set; }

    [JsonPropertyName("is_afk")]
    public bool IsAfk { get; set; }

    [JsonPropertyName("is_screen_locked")]
    public bool IsScreenLocked { get; set; }

    [JsonPropertyName("current_app_name")]
    public string? CurrentAppName { get; set; }
}

public sealed class CategorySummary
{
    [JsonPropertyName("category_name")]
    public string CategoryName { get; set; } = "";

    [JsonPropertyName("duration_secs")]
    public long DurationSecs { get; set; }
}

public sealed class SummarySnapshot
{
    [JsonPropertyName("total_active_secs")]
    public long TotalActiveSecs { get; set; }

    [JsonPropertyName("productivity_pulse")]
    public double ProductivityPulse { get; set; }

    [JsonPropertyName("by_category")]
    public List<CategorySummary> ByCategory { get; set; } = [];
}

public sealed class Category
{
    [JsonPropertyName("id")]
    public long Id { get; set; }

    [JsonPropertyName("name")]
    public string Name { get; set; } = "";
}

public sealed class ManualEntry
{
    [JsonPropertyName("id")]
    public long Id { get; set; }

    [JsonPropertyName("description")]
    public string Description { get; set; } = "";

    [JsonPropertyName("category_id")]
    public long? CategoryId { get; set; }
}

public sealed class TimerSnapshot
{
    [JsonPropertyName("active")]
    public ManualEntry? Active { get; set; }
}

public sealed class StartTimerRequest
{
    [JsonPropertyName("description")]
    public string Description { get; set; } = "";

    [JsonPropertyName("category_id")]
    public long? CategoryId { get; set; }
}
