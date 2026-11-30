package cloud.gitwide.ampverse;
import org.junit.Test;
import static org.junit.Assert.*;
public class HeldSectionLoopTest {
    @Test public void releaseCapturesThePlayedSection(){HeldSectionLoop loop=new HeldSectionLoop("song",12000);assertFalse(loop.active());assertTrue(loop.finish(16200,60000));assertEquals(12000,loop.start);assertEquals(16200,loop.end);assertTrue(loop.active());}
    @Test public void shortTapPauseOrReverseSeekDoesNotCreateASection(){assertFalse(new HeldSectionLoop("song",1000).finish(1100,60000));assertFalse(new HeldSectionLoop("song",1000).finish(1000,60000));assertFalse(new HeldSectionLoop("song",1000).finish(500,60000));}
    @Test public void endStaysInsideTheSongAndUnknownDurationStillWorks(){HeldSectionLoop loop=new HeldSectionLoop("song",1000);assertTrue(loop.finish(7000,5000));assertEquals(4999,loop.end);assertTrue(new HeldSectionLoop("song",1000).finish(3000,-1));}
}
