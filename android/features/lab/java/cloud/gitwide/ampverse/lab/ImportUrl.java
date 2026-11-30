package cloud.gitwide.ampverse.lab;

import java.net.URI;
import java.util.Locale;
import org.json.JSONObject;

/** One explicit source per import; unsupported services never reach a generic extractor. */
public final class ImportUrl {
    private ImportUrl() {}
    public enum Provider {
        YOUTUBE("YouTube", "Youtube"), SUNO("Suno", ""),
        SOUNDCLOUD("SoundCloud", "Soundcloud"), BANDCAMP("Bandcamp", "Bandcamp");
        public final String label, extractor;
        Provider(String label, String extractor) { this.label=label;this.extractor=extractor; }
    }
    public static Provider provider(String input) {
        URI uri;
        try { uri=URI.create(input.trim()); }
        catch(Exception error) { throw new IllegalArgumentException("Paste a complete music link."); }
        if (!"https".equalsIgnoreCase(uri.getScheme()) || uri.getUserInfo()!=null || uri.getPort()!=-1)
            throw new IllegalArgumentException("Use a secure music link without a username or custom port.");
        String host=uri.getHost()==null?"":uri.getHost().toLowerCase(Locale.ROOT);
        if(SunoImport.recognizes(input)) return Provider.SUNO;
        switch(host) {
            case "youtu.be":case "youtube.com":case "www.youtube.com":case "m.youtube.com":case "music.youtube.com":return Provider.YOUTUBE;
            case "soundcloud.com":case "www.soundcloud.com":case "m.soundcloud.com":return Provider.SOUNDCLOUD;
            case "pandora.com":case "www.pandora.com":throw new IllegalArgumentException("Pandora offline music stays in Pandora. It cannot be imported as an MP3 into AMP Verse.");
            default:
                if(host.matches("[a-z0-9-]+\\.bandcamp\\.com")&&!host.startsWith("www."))return Provider.BANDCAMP;
                throw new IllegalArgumentException("This source is not supported. Use a YouTube, Suno, SoundCloud or Bandcamp song link, or open a downloaded audio file.");
        }
    }
    public static String normalize(String input) {
        Provider source=provider(input);
        if(source==Provider.SUNO)return SunoImport.normalize(input);
        if(source==Provider.YOUTUBE)return YouTubeUrl.normalize(input);
        URI uri=URI.create(input.trim());String path=uri.getPath().replaceAll("/+$", "");
        if(!path.matches("/[A-Za-z0-9_-]+/[A-Za-z0-9_-]+"))throw new IllegalArgumentException("Choose one song, not a profile, album or playlist.");
        String first=path.split("/")[1];
        if(source==Provider.BANDCAMP&&!first.equals("track")||source==Provider.SOUNDCLOUD&&java.util.Arrays.asList("discover","charts","search","you","sets","stations").contains(first))throw new IllegalArgumentException("Choose one song, not a profile, album or playlist.");
        return "https://"+(source==Provider.SOUNDCLOUD?"soundcloud.com":uri.getHost().toLowerCase(Locale.ROOT))+path;
    }
    static void validateInfo(String input, JSONObject info) {
        Provider source=provider(input);
        if(info.has("entries")||info.optBoolean("is_live")||info.optBoolean("has_drm")||java.util.Arrays.asList("is_live","is_upcoming").contains(info.optString("live_status")))throw new IllegalArgumentException("Choose one completed, downloadable song; playlists, live broadcasts and protected audio are not imported.");
        double duration=info.optDouble("duration",0);
        if(!Double.isFinite(duration)||duration<=0||duration>14400)throw new IllegalArgumentException("Choose audio up to four hours long with a known duration.");
        boolean same;
        if(source==Provider.YOUTUBE)same=normalize(input).equals("https://www.youtube.com/watch?v="+info.optString("id"));
        else try{same=normalize(input).equals(normalize(info.optString("webpage_url")));}catch(Exception error){same=false;}
        if(!same)throw new IllegalArgumentException("The source returned a different song. No audio was imported.");
    }
}
