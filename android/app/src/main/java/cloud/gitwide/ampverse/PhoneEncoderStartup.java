package cloud.gitwide.ampverse;

import java.io.IOException;
import java.util.function.BooleanSupplier;

/** Bounded codec readiness probe, before the live master capture is attached. */
final class PhoneEncoderStartup {
    interface Pipe {
        int write(byte[] silence,int offset,int length)throws IOException;
        int read(byte[] encoded)throws IOException;
    }
    interface Clock {long nanos();void pause()throws IOException;}
    static void prepare(Pipe pipe,Clock clock,BooleanSupplier cancelled)throws IOException {
        long deadline=clock.nanos()+2_000_000_000L;
        byte[] silence=new byte[1920],encoded=new byte[4096];
        int written=0;
        PhoneMp3Warmup warmup=new PhoneMp3Warmup();
        while(!cancelled.getAsBoolean()){
            int read=pipe.read(encoded);
            if(read<0||read>encoded.length)throw new IOException("Invalid codec startup read");
            if(read>0){warmup.append(encoded,read);if(warmup.ready())return;}
            // At most 1/6 second of PCM, never real music and never sent to a receiver.
            if(written<32000){
                int requested=Math.min(silence.length,32000-written);
                int count=pipe.write(silence,0,requested);
                if(count<0||count>requested)throw new IOException("Invalid codec startup write");
                written+=count;
            }
            if(clock.nanos()>=deadline)throw new IOException("Phone encoder did not produce an MP3 frame during startup");
            clock.pause();
        }
    }
}
