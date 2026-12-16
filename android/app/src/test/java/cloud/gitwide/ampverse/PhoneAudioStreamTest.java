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
    @Test public void stoppingOneOutputKeepsTheOtherPlaying()throws Exception{
        try(PhoneAudioStream output=new PhoneAudioStream(InetAddress.getLoopbackAddress())){
            PhoneLiveSession session=new PhoneLiveSession(PhoneAudioStream.IDENTITY,output);
            session.begin();
            URL first=new URL(output.openOutput("127.0.0.1")),second=new URL(output.openOutput("127.0.0.1"));
            assertNotEquals(first.getPath(),second.getPath());
            try(Socket a=new Socket("127.0.0.1",first.getPort());
                Socket b=new Socket("127.0.0.1",second.getPort())){
                InputStream firstAudio=request(a,first.getPath()),secondAudio=request(b,second.getPath());
                session.send(new byte[]{1},1);
                assertEquals(1,firstAudio.read());assertEquals(1,secondAudio.read());
                assertFalse(output.removeOutput(first.toString()));
                assertFalse(output.hasOutput(first.toString()));
                assertTrue(output.hasOutput(second.toString()));
                assertEquals(-1,firstAudio.read());
                session.send(new byte[]{2},1);
                assertEquals(2,secondAudio.read());
                assertTrue(output.removeOutput(second.toString()));
                assertEquals(-1,secondAudio.read());
            }finally{session.cancel();session.finish();}
        }
    }
    @Test public void pairedAmpAndHttpSpeakerGetTheSameMasterAndCanStopSeparately()throws Exception{
        try(PhoneAudioStream output=new PhoneAudioStream(InetAddress.getLoopbackAddress())){
            PhoneLiveSession producer=new PhoneLiveSession(PhoneAudioStream.IDENTITY,output);
            producer.begin();
            var remotePackets=new java.util.concurrent.LinkedBlockingQueue<Integer>();
            var ready=new java.util.concurrent.CountDownLatch(1);
            var stopped=new java.util.concurrent.CountDownLatch(1);
            var identity=new PhoneLiveSession.Identity("server","stream","library");
            var peer=new PhoneLiveSession(identity,new PhoneLiveSession.Transport(){
                public PhoneLiveSession.Identity verify(){return identity;}
                public PhoneLiveSession.Started start(String previous){return new PhoneLiveSession.Started("fixture",0,true,true);}
                public long upload(String token,long sequence,byte[] packet){remotePackets.add((int)packet[0]);return sequence+1;}
                public void stop(String token){stopped.countDown();}
                public void abort(){}
            });
            String base="http://127.0.0.1:8787";
            output.openRemote(base,peer,message->{if("Cast started".equals(message))ready.countDown();},()->{});
            assertTrue(ready.await(2,java.util.concurrent.TimeUnit.SECONDS));
            URL speaker=new URL(output.openOutput("127.0.0.1"));
            try(Socket socket=new Socket("127.0.0.1",speaker.getPort())){
                InputStream audio=request(socket,speaker.getPath());
                producer.send(new byte[]{7},1);
                assertEquals(Integer.valueOf(7),remotePackets.poll(2,java.util.concurrent.TimeUnit.SECONDS));
                assertEquals(7,audio.read());
                assertTrue(output.receivesRemote(base+"/listen.mp3"));
                assertFalse(output.removeRemote(base));
                assertTrue(stopped.await(2,java.util.concurrent.TimeUnit.SECONDS));
                assertTrue(output.hasOutput(speaker.toString()));
                producer.send(new byte[]{8},1);
                assertEquals(8,audio.read());
                assertTrue(remotePackets.isEmpty());
            }finally{producer.cancel();producer.finish();}
        }
    }
    @Test public void stalledAmpReceiverDoesNotInterruptAnHttpSpeaker()throws Exception{
        try(PhoneAudioStream output=new PhoneAudioStream(InetAddress.getLoopbackAddress())){
            PhoneLiveSession producer=new PhoneLiveSession(PhoneAudioStream.IDENTITY,output);
            producer.begin();
            var ready=new java.util.concurrent.CountDownLatch(1);
            var stalled=new java.util.concurrent.CountDownLatch(1);
            var released=new java.util.concurrent.CountDownLatch(1);
            var identity=new PhoneLiveSession.Identity("server","stream","library");
            var peer=new PhoneLiveSession(identity,new PhoneLiveSession.Transport(){
                public PhoneLiveSession.Identity verify(){return identity;}
                public PhoneLiveSession.Started start(String previous){return new PhoneLiveSession.Started("fixture",0,true,true);}
                public long upload(String token,long sequence,byte[] packet)throws IOException{
                    stalled.countDown();
                    try{released.await(5,java.util.concurrent.TimeUnit.SECONDS);}
                    catch(InterruptedException error){Thread.currentThread().interrupt();}
                    throw new IOException("Fixture closed");
                }
                public void stop(String token){}
                public void abort(){released.countDown();}
            });
            String base="http://127.0.0.1:8787";
            output.openRemote(base,peer,message->{if("Cast started".equals(message))ready.countDown();},()->{});
            assertTrue(ready.await(2,java.util.concurrent.TimeUnit.SECONDS));
            URL speaker=new URL(output.openOutput("127.0.0.1"));
            try(Socket socket=new Socket("127.0.0.1",speaker.getPort())){
                InputStream audio=request(socket,speaker.getPath());
                producer.send(new byte[]{0},1);
                assertTrue(stalled.await(2,java.util.concurrent.TimeUnit.SECONDS));
                assertEquals(0,audio.read());
                for(int i=1;i<=40;i++){
                    producer.send(new byte[]{(byte)i},1);
                    assertEquals(i,audio.read());
                }
                assertFalse(output.hasRemote(base));
                assertTrue(output.hasOutput(speaker.toString()));
            }finally{producer.cancel();producer.finish();}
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
