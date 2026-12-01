package cloud.gitwide.ampverse;

import org.junit.Test;
import static org.junit.Assert.*;
import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;

public class PhoneAudioStreamTest {
    private static InputStream request(Socket socket,String path)throws Exception{
        socket.setSoTimeout(2000);socket.getOutputStream().write(("GET "+path+" HTTP/1.1\r\nHost: fixture\r\n\r\n").getBytes(StandardCharsets.US_ASCII));
        InputStream in=socket.getInputStream();int state=0,n;while((n=in.read())!=-1){state=(state==0&&n==13)?1:(state==1&&n==10)?2:(state==2&&n==13)?3:(state==3&&n==10)?4:0;if(state==4)return in;}throw new EOFException();
    }
    @Test public void receiverGetsOnlyCurrentMasterPacketsAndStopClosesIt()throws Exception{
        try(PhoneAudioStream output=new PhoneAudioStream(InetAddress.getLoopbackAddress())){
            PhoneLiveSession session=new PhoneLiveSession(PhoneAudioStream.IDENTITY,output);session.begin();session.send(new byte[]{1,2,3},3);
            URL url=new URL(output.url("127.0.0.1"));try(Socket receiver=new Socket("127.0.0.1",url.getPort())){
                InputStream audio=request(receiver,url.getPath());session.send(new byte[]{7,8,9},3);assertArrayEquals(new byte[]{7,8,9},audio.readNBytes(3));
                session.cancel();assertEquals(-1,audio.read());session.finish();
            }
        }
    }
    @Test public void unknownPathsCannotReadFilesOrAudio()throws Exception{
        try(PhoneAudioStream output=new PhoneAudioStream(InetAddress.getLoopbackAddress())){
            URL url=new URL(output.url("127.0.0.1"));try(Socket receiver=new Socket("127.0.0.1",url.getPort())){
                receiver.setSoTimeout(2000);receiver.getOutputStream().write("GET /library.json HTTP/1.1\r\nHost: fixture\r\n\r\n".getBytes(StandardCharsets.US_ASCII));String response=new String(receiver.getInputStream().readAllBytes(),StandardCharsets.US_ASCII);assertTrue(response.startsWith("HTTP/1.1 404"));assertFalse(response.contains("audio/mpeg"));
            }
        }
    }
    @Test public void duplicateOrStalePacketSequencesAreRejected()throws Exception{
        try(PhoneAudioStream output=new PhoneAudioStream(InetAddress.getLoopbackAddress())){
            PhoneLiveSession.Started started=output.start(null);assertEquals(1,output.upload(started.token,0,new byte[]{1}));
            try{output.upload(started.token,0,new byte[]{1});fail("Stale packet must not replay");}catch(PhoneLiveSession.Rejected expected){}
            output.close();try{output.verify();fail("Closed stream must stay closed");}catch(IOException expected){}
        }
    }
}
