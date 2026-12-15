using System.Net.Http.Headers;
using System.Text;
using System.Text.Json;

namespace TimeApp;

public sealed class TimeApiClient : IDisposable
{
    public const string BaseUrl = "http://127.0.0.1:5600";

    private static readonly JsonSerializerOptions JsonOptions = new()
    {
        DefaultIgnoreCondition = System.Text.Json.Serialization.JsonIgnoreCondition.WhenWritingNull,
    };

    private readonly HttpClient _http;

    public TimeApiClient()
    {
        var handler = new HttpClientHandler { UseProxy = false };
        _http = new HttpClient(handler) { Timeout = TimeSpan.FromSeconds(4) };
    }

    public async Task<bool> IsHealthyAsync()
    {
        try
        {
            using var response = await _http.GetAsync($"{BaseUrl}/api/v1/health");
            return response.IsSuccessStatusCode;
        }
        catch (HttpRequestException)
        {
            return false;
        }
        catch (TaskCanceledException)
        {
            return false;
        }
    }

    public Task<StatusSnapshot?> GetStatusAsync(string token) =>
        GetAsync<StatusSnapshot>("/api/v1/status", token);

    public Task<SummarySnapshot?> GetSummaryAsync(string token, long from, long to) =>
        GetAsync<SummarySnapshot>($"/api/v1/summary?from={from}&to={to}", token);

    public Task<List<Category>?> GetCategoriesAsync(string token) =>
        GetAsync<List<Category>>("/api/v1/categories", token);

    public Task<TimerSnapshot?> GetTimerAsync(string token) =>
        GetAsync<TimerSnapshot>("/api/v1/timer", token);

    public async Task<bool> StartTimerAsync(string token, string description, long? categoryId)
    {
        var payload = new StartTimerRequest
        {
            Description = description,
            CategoryId = categoryId,
        };
        return await SendAsync(HttpMethod.Post, "/api/v1/timer/start", token, payload);
    }

    public Task<bool> StopTimerAsync(string token) =>
        SendAsync(HttpMethod.Post, "/api/v1/timer/stop", token, null);

    private async Task<T?> GetAsync<T>(string path, string token)
    {
        using var request = Authorized(HttpMethod.Get, path, token);
        using var response = await _http.SendAsync(request);
        if (!response.IsSuccessStatusCode)
        {
            return default;
        }

        await using var stream = await response.Content.ReadAsStreamAsync();
        return await JsonSerializer.DeserializeAsync<T>(stream, JsonOptions);
    }

    private async Task<bool> SendAsync(HttpMethod method, string path, string token, object? body)
    {
        using var request = Authorized(method, path, token);
        if (body != null)
        {
            request.Content = new StringContent(
                JsonSerializer.Serialize(body, JsonOptions),
                Encoding.UTF8,
                "application/json");
        }

        using var response = await _http.SendAsync(request);
        return response.IsSuccessStatusCode;
    }

    private static HttpRequestMessage Authorized(HttpMethod method, string path, string token)
    {
        var request = new HttpRequestMessage(method, BaseUrl + path);
        request.Headers.Authorization = new AuthenticationHeaderValue("Bearer", token);
        return request;
    }

    public void Dispose() => _http.Dispose();
}
