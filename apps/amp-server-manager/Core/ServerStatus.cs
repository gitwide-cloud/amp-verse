using System.Text.Json.Nodes;

namespace Amp.ServerManager;

/// <summary>What the tray shows about the running server, from its public /api/status.</summary>
public sealed record ServerStatus(string? Version, bool Playing, int Listeners, string? Update, bool Updating)
{
    public static ServerStatus? Parse(string json)
    {
        try {
            if (JsonNode.Parse(json) is not JsonObject root) return null;
            var listeners = (int?)root["listeners"] ?? 0;
            var playing = ((bool?)root["server_output"] ?? false) || ((bool?)root["running"] ?? false) || listeners > 0;
            var update = root["update"] as JsonObject;
            return new ServerStatus((string?)root["build"]?["version"], playing, listeners,
                (string?)update?["status"], (bool?)update?["busy"] ?? false);
        } catch (Exception e) when (e is System.Text.Json.JsonException or InvalidOperationException or FormatException) {
            return null;
        }
    }

    /// <summary>One line for the tray menu and tooltip.</summary>
    public string Line()
    {
        var parts = new List<string> { "Running" + (Version is null ? "" : " · v" + Version) };
        if (Playing) parts.Add(Listeners > 0 ? $"playing to {Listeners} listener{(Listeners == 1 ? "" : "s")}" : "playing");
        if (Updating && !string.IsNullOrWhiteSpace(Update)) parts.Add(Update!);
        return string.Join(" · ", parts);
    }
}
