package cloud.gitwide.ampverse;

import androidx.media3.common.MediaItem;
import androidx.media3.common.MediaMetadata;
import androidx.test.ext.junit.runners.AndroidJUnit4;
import org.junit.Test;
import org.junit.runner.RunWith;
import java.util.*;
import static org.junit.Assert.*;

@RunWith(AndroidJUnit4.class)
public class SongIdentityDeviceTest {
    private MediaItem song(String id,String title) {
        return new MediaItem.Builder().setMediaId(id).setUri("file:///"+id+".mp3")
            .setMediaMetadata(new MediaMetadata.Builder().setArtist("Artist").setTitle(title).build()).build();
    }
    @Test public void removedPlayingAndRecentItemsKeepTheirIdentityDuringRefill() {
        MediaItem current=song("removed","Song (Radio Edit)"),copy=song("copy","Song (Extended Mix)");
        MediaItem heard=song("heard","Previous (Club_Remix)"),edit=song("edit","Previous (Radio-Edit)"),next=song("next","Next");
        List<MediaItem> candidates=Arrays.asList(copy,edit,next);
        assertEquals(Collections.singletonList(next),PhoneSmartRules.repeatCandidates(candidates,Collections.singletonList(heard),current,Collections.emptyList(),5));
        assertTrue(PhoneSmartRules.repeatCandidates(Collections.singletonList(copy),Collections.emptyList(),current,Collections.emptyList(),5).isEmpty());
    }
    @Test public void loadedDeckAliasesRemainExcludedWhenRecentHistoryRelaxes() {
        MediaItem loaded=song("loaded","Song (Radio Edit)"),edit=song("edit","Song (Extended Mix)");
        assertTrue(PhoneSmartRules.repeatCandidates(Collections.singletonList(edit),Collections.emptyList(),null,Collections.singletonList(loaded),0).isEmpty());
        assertNull(DjLogic.replacement(androidx.test.platform.app.InstrumentationRegistry.getInstrumentation().getTargetContext(),null,
            Collections.singletonList(edit),new org.json.JSONObject(),Collections.emptyList(),Collections.singletonList(loaded)));
    }
}
