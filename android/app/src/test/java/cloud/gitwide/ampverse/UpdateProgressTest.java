package cloud.gitwide.ampverse;
import org.junit.Test;
import static org.junit.Assert.*;
public class UpdateProgressTest {
    @Test public void cardsReceiveChangedProgressAndDownloadsHaveOneOwner() {
        final int[] events={0};Runnable listener=()->events[0]++;
        UpdateProgress.listen(listener);
        try {
            assertTrue(UpdateProgress.begin("fixture-core"));
            assertFalse(UpdateProgress.begin("fixture-addon"));
            UpdateProgress.publish("fixture-core","Downloading",20,true);
            UpdateProgress.publish("fixture-core","Downloading",20,true);
            UpdateProgress.publish("fixture-core","Downloading",21,true);
            assertEquals(2,events[0]);
            assertEquals(21,UpdateProgress.get("fixture-core").percent);
            UpdateProgress.end("fixture-addon");
            assertFalse(UpdateProgress.begin("fixture-other"));
            UpdateProgress.end("fixture-core");
            assertTrue(UpdateProgress.begin("fixture-addon"));
        } finally { UpdateProgress.end("fixture-core");UpdateProgress.end("fixture-addon");UpdateProgress.unlisten(listener); }
    }
}
