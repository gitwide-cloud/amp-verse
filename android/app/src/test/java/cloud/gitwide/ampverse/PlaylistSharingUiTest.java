package cloud.gitwide.ampverse;

import org.junit.Test;
import static org.junit.Assert.*;

public class PlaylistSharingUiTest {
    @Test public void acceptsOnlyAnAmpVersePlaylistLinkWithAnExactCode() {
        String code="60177dd1-a227-4311-a038-456868286cdc";
        assertEquals(code,PlaylistSharingUi.linkCode(" ampverse://playlist/"+code+"\n"));
        assertThrows(IllegalArgumentException.class,()->PlaylistSharingUi.linkCode("https://example.com/"+code));
        assertThrows(IllegalArgumentException.class,()->PlaylistSharingUi.linkCode("ampverse://playlist/"+code+"/extra"));
        assertThrows(IllegalArgumentException.class,()->PlaylistSharingUi.linkCode("ampverse://playlist/1-2-3-4-5"));
    }
}
