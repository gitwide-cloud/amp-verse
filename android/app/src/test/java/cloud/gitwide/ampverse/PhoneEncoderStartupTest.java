package cloud.gitwide.ampverse;

import java.io.IOException;
import org.junit.Test;
import static org.junit.Assert.*;

public class PhoneEncoderStartupTest {
    private static final class Clock implements PhoneEncoderStartup.Clock {
        long now;public long nanos(){return now;}public void pause(){now+=1_000_000;}
    }
    @Test public void waitsForCodecBeyondLiveWriteDeadlineBeforeReadiness()throws Exception {
        Clock clock=new Clock();int[] written={0};
        PhoneEncoderStartup.prepare(new PhoneEncoderStartup.Pipe(){
            public int write(byte[] bytes,int offset,int length){for(byte value:bytes)assertEquals(0,value);written[0]+=length;return length;}
            public int read(byte[] bytes){if(clock.now<400_000_000)return 0;byte[] frame=PhoneMp3WarmupTest.frame();System.arraycopy(frame,0,bytes,0,frame.length);return frame.length;}
        },clock,()->false);
        assertTrue(clock.now>=400_000_000);assertTrue(clock.now<2_000_000_000L);assertTrue(written[0]<=32000);
    }
    @Test public void failsWithoutAFrameWithinBoundedStartupBudget()throws Exception {
        Clock clock=new Clock();int[] written={0};
        assertThrows(IOException.class,()->PhoneEncoderStartup.prepare(new PhoneEncoderStartup.Pipe(){
            public int write(byte[] bytes,int offset,int length){written[0]+=length;return length;}
            public int read(byte[] bytes){return 0;}
        },clock,()->false));
        assertEquals(2_000_000_000L,clock.now);assertEquals(32000,written[0]);
    }
    @Test public void cancellationDoesNotFeedOrReadTheCodec()throws Exception {
        PhoneEncoderStartup.prepare(new PhoneEncoderStartup.Pipe(){
            public int write(byte[] bytes,int offset,int length){throw new AssertionError("Cancelled write");}
            public int read(byte[] bytes){throw new AssertionError("Cancelled read");}
        },new Clock(),()->true);
    }
}
