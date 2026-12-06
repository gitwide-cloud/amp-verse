package cloud.gitwide.ampverse;
import static org.junit.Assert.*;
import java.util.ArrayList;
import org.junit.Test;
public final class LoudnessProbeJobTest {
  @Test public void windowsMatchNativeFractionsAndRespectCues(){
    ArrayList<long[]> ranges=LoudnessProbeJob.plan(200000,10.,190.);
    assertEquals(3,ranges.size());assertArrayEquals(new long[]{41000,51000},ranges.get(0));
    assertArrayEquals(new long[]{95000,105000},ranges.get(1));assertArrayEquals(new long[]{149000,159000},ranges.get(2));
    for(long[] r:LoudnessProbeJob.plan(3000,0,null)){assertTrue(r[0]>=0);assertTrue(r[1]<=3000);assertEquals(1000,r[1]-r[0]);}
  }
  @Test public void shortClipsAndInvalidRegionsAreExplicit(){
    assertTrue(LoudnessProbeJob.plan(2999,0,null).isEmpty());
    assertThrows(IllegalArgumentException.class,()->LoudnessProbeJob.plan(-1,0,null));
    assertThrows(IllegalArgumentException.class,()->LoudnessProbeJob.plan(1000,2.,null));
    assertThrows(IllegalArgumentException.class,()->LoudnessProbeJob.plan(21600001,0,null));
    assertThrows(IllegalArgumentException.class,()->LoudnessProbeJob.plan(12000,0,Double.NaN));
  }
}
