package cloud.gitwide.ampverse;

import static org.junit.Assert.*;
import java.io.IOException;
import java.util.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.*;
import org.junit.Test;

public final class PhoneMasterUploadTest {
  static final PhoneLiveSession.Identity ID=new PhoneLiveSession.Identity("server","station","library");
  static class Transport implements PhoneLiveSession.Transport {
    volatile int starts,stops;
    final List<byte[]> sent=new CopyOnWriteArrayList<>();
    public PhoneLiveSession.Identity verify(){return ID;}
    public PhoneLiveSession.Started start(String previous){starts++;return new PhoneLiveSession.Started("owner",0,true,true);}
    public long upload(String token,long sequence,byte[] data)throws IOException{sent.add(data.clone());return sequence+1;}
    public void stop(String token){stops++;}
    public void abort(){}
  }
  static void await(java.util.function.BooleanSupplier ready)throws Exception{
    long end=System.nanoTime()+TimeUnit.SECONDS.toNanos(3);
    while(!ready.getAsBoolean()){if(System.nanoTime()>end)fail("Upload worker stalled");Thread.sleep(1);}
  }
  static void waitOn(CountDownLatch latch)throws IOException{
    try{if(!latch.await(2,TimeUnit.SECONDS))throw new IOException("Fixture wait timed out");}
    catch(InterruptedException error){Thread.currentThread().interrupt();throw new IOException(error);}
  }

  @Test public void networkBacklogPreservesOrderAndCopiesProducerPackets()throws Exception{
    CountDownLatch blocked=new CountDownLatch(1),release=new CountDownLatch(1);
    Transport transport=new Transport(){@Override public long upload(String token,long sequence,byte[] bytes)throws IOException{
      if(sequence==0){blocked.countDown();waitOn(release);}return super.upload(token,sequence,bytes);
    }};
    PhoneLiveSession session=new PhoneLiveSession(ID,transport);session.begin();AtomicInteger delivered=new AtomicInteger();
    try(PhoneMasterUpload upload=new PhoneMasterUpload(session,new MasterPcmQueue(4),new AtomicBoolean(),()->true,()->true,()->{},delivered::incrementAndGet)){
      upload.packet(new byte[]{1},1);assertTrue(blocked.await(2,TimeUnit.SECONDS));
      byte[] reused=new byte[1];for(int value=2;value<=20;value++){reused[0]=(byte)value;upload.packet(reused,1);}reused[0]=99;
      release.countDown();await(()->delivered.get()==20);assertNull(upload.failure());
      for(int value=1;value<=20;value++)assertArrayEquals(new byte[]{(byte)value},transport.sent.get(value-1));
    }finally{release.countDown();session.finish();}
  }

  @Test public void boundedBacklogRejectsAdditionalLivePackets()throws Exception{
    CountDownLatch blocked=new CountDownLatch(1),release=new CountDownLatch(1);
    Transport transport=new Transport(){@Override public long upload(String token,long sequence,byte[] bytes)throws IOException{
      blocked.countDown();waitOn(release);return super.upload(token,sequence,bytes);
    }};
    PhoneLiveSession session=new PhoneLiveSession(ID,transport);session.begin();
    PhoneMasterUpload upload=new PhoneMasterUpload(session,new MasterPcmQueue(4),new AtomicBoolean(),()->true,()->true,()->{},()->{});
    try{
      byte[] packet=new byte[PhoneLiveSession.MAX_PACKET];upload.packet(packet,packet.length);
      assertTrue(blocked.await(2,TimeUnit.SECONDS));
      for(int i=0;i<PhoneMasterUpload.MAX_QUEUED_BYTES/packet.length;i++)upload.packet(packet,packet.length);
      IOException error=assertThrows(IOException.class,()->upload.packet(packet,packet.length));
      assertTrue(error.getMessage().contains("bounded budget"));
    }finally{release.countDown();upload.close();session.finish();}
  }

  @Test public void rejectedOwnerStopsEncodingAndKeepsOriginalFailure()throws Exception{
    Transport transport=new Transport(){@Override public long upload(String token,long sequence,byte[] bytes)throws IOException{
      throw new PhoneLiveSession.Rejected("Owner replaced");
    }};
    PhoneLiveSession session=new PhoneLiveSession(ID,transport);session.begin();AtomicBoolean stopped=new AtomicBoolean();CountDownLatch cancelled=new CountDownLatch(1);
    try(PhoneMasterUpload upload=new PhoneMasterUpload(session,new MasterPcmQueue(4),stopped,()->true,()->true,cancelled::countDown,()->fail("Unacknowledged audio cannot be on air"))){
      upload.packet(new byte[]{1},1);assertTrue(cancelled.await(2,TimeUnit.SECONDS));
      assertTrue(stopped.get());assertTrue(upload.failure() instanceof PhoneLiveSession.Rejected);assertEquals("Owner replaced",upload.failure().getMessage());
    }finally{session.finish();}
  }

  @Test public void noProofNeverClaimsHost()throws Exception{
    Transport transport=new Transport();PhoneLiveSession session=new PhoneLiveSession(ID,transport);
    try(PhoneMasterUpload upload=new PhoneMasterUpload(session,new MasterPcmQueue(4),new AtomicBoolean(),()->true,()->true,()->{},()->{})){}
    session.finish();assertEquals(0,transport.starts);assertEquals(0,transport.stops);
  }

  @Test public void splitMp3FramesSurviveDelayedInitialClaimByteForByte()throws Exception{
    CountDownLatch claiming=new CountDownLatch(1),release=new CountDownLatch(1);AtomicInteger delivered=new AtomicInteger();
    Transport transport=new Transport(){@Override public PhoneLiveSession.Started start(String previous){
      claiming.countDown();try{waitOn(release);}catch(IOException error){throw new AssertionError(error);}return super.start(previous);
    }};
    PhoneLiveSession session=new PhoneLiveSession(ID,transport);MasterPcmQueue pcm=new MasterPcmQueue(4);
    byte[] stream=new byte[576*3];for(int i=0;i<3;i++)System.arraycopy(PhoneMp3WarmupTest.frame(),0,stream,i*576,576);
    try(PhoneMasterUpload upload=new PhoneMasterUpload(session,pcm,new AtomicBoolean(),()->true,()->true,()->{},delivered::incrementAndGet)){
      byte[] proof=Arrays.copyOfRange(stream,0,581);upload.packet(proof,proof.length);
      assertTrue(claiming.await(2,TimeUnit.SECONDS));assertTrue(pcm.captureSuspended());
      byte[] middle=Arrays.copyOfRange(stream,581,700),more=Arrays.copyOfRange(stream,700,1190);
      upload.packet(middle,middle.length);upload.packet(more,more.length);
      release.countDown();await(()->delivered.get()==3);pcm.read(new short[2],1);assertFalse(pcm.captureSuspended());
      byte[] tail=Arrays.copyOfRange(stream,1190,stream.length);upload.packet(tail,tail.length);await(()->delivered.get()==4);
      java.io.ByteArrayOutputStream received=new java.io.ByteArrayOutputStream();for(byte[] bytes:transport.sent)received.write(bytes);
      assertArrayEquals("No partial-frame byte holes around startup control",stream,received.toByteArray());
    }finally{release.countDown();session.finish();}
  }

  @Test public void closeAbortsAndJoinsARequestThatIgnoresThreadInterruption()throws Exception{
    CountDownLatch sending=new CountDownLatch(1),aborted=new CountDownLatch(1),exited=new CountDownLatch(1);
    Transport transport=new Transport(){
      @Override public long upload(String token,long sequence,byte[] bytes)throws IOException{
        sending.countDown();try{
          while(true)try{aborted.await();break;}catch(InterruptedException ignored){}
          throw new IOException("Request aborted");
        }finally{exited.countDown();}
      }
      @Override public void abort(){aborted.countDown();}
    };
    PhoneLiveSession session=new PhoneLiveSession(ID,transport);session.begin();
    PhoneMasterUpload upload=new PhoneMasterUpload(session,new MasterPcmQueue(4),new AtomicBoolean(),()->true,()->true,()->{},()->{});
    upload.packet(new byte[]{1},1);assertTrue(sending.await(2,TimeUnit.SECONDS));
    try{
      assertThrows(PhoneLiveSession.Rejected.class,upload::close);
      assertEquals("Close joins the aborted request before returning",0,exited.getCount());
    }finally{aborted.countDown();session.finish();}
  }
}
