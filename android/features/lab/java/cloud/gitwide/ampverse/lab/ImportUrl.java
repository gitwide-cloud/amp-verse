package cloud.gitwide.ampverse.lab;

/** Provider selection belongs to Lab, not the YouTube-only extractor. */
public final class ImportUrl {
    private ImportUrl() {}
    public static String normalize(String input) {
        return SunoImport.recognizes(input) ? SunoImport.normalize(input) : YouTubeUrl.normalize(input);
    }
}
