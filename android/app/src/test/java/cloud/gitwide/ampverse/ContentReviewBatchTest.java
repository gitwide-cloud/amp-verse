package cloud.gitwide.ampverse;

import static org.junit.Assert.*;
import java.io.IOException;
import java.util.*;
import java.util.concurrent.*;
import org.junit.Test;

public final class ContentReviewBatchTest {
  @Test public void busySharedLaneRejectsBatchWithoutSavingAnySong() throws Exception {
    CountDownLatch entered=new CountDownLatch(1),release=new CountDownLatch(1);
    Future<?> active=ContentReviewProtocol.submit(()->{entered.countDown();try{release.await();}catch(InterruptedException e){Thread.currentThread().interrupt();}});
    try {
      assertTrue(entered.await(2,TimeUnit.SECONDS));
      ContentReviewBatch batch=new ContentReviewBatch(2,index->fail("Busy lane must not save"),progress->{});
      assertThrows(RejectedExecutionException.class,batch::start);
    } finally {release.countDown();active.get(2,TimeUnit.SECONDS);}
  }
  @Test public void oneFailedOwnerDoesNotRewriteOrRepeatConfirmedSongs() {
    List<Integer> attempts=new ArrayList<>();List<ContentReviewBatch.Progress> events=new ArrayList<>();
    ContentReviewBatch batch=new ContentReviewBatch(3,index->{attempts.add(index);if(index==1)throw new IOException("Source changed");},events::add);
    batch.run();
    assertEquals(Arrays.asList(0,1,2),attempts);
    ContentReviewBatch.Progress done=events.get(events.size()-1);
    assertTrue(done.finished);assertFalse(done.cancelled);
    assertEquals(3,done.processed);assertEquals(2,done.saved);assertEquals(1,done.failed);
    assertEquals("Source changed",done.firstError);
    assertEquals(1,done.failures.size());assertEquals(1,done.failures.get(0).index);assertEquals("Source changed",done.failures.get(0).reason);
    assertThrows(UnsupportedOperationException.class,()->done.failures.clear());
  }
  @Test public void finalReportRetainsEveryFailedSongAndReason(){
    List<ContentReviewBatch.Progress> events=new ArrayList<>();
    new ContentReviewBatch(3,index->{throw new IOException("Problem "+index);},events::add).run();
    ContentReviewBatch.Progress result=events.get(events.size()-1);assertEquals(3,result.failures.size());
    for(int i=0;i<3;i++){assertEquals(i,result.failures.get(i).index);assertEquals("Problem "+i,result.failures.get(i).reason);}
  }
  @Test public void cancelFinishesTheCurrentSaveAndNeverStartsAnother() throws Exception {
    CountDownLatch saving=new CountDownLatch(1),finish=new CountDownLatch(1);
    List<Integer> committed=Collections.synchronizedList(new ArrayList<>());
    List<ContentReviewBatch.Progress> events=Collections.synchronizedList(new ArrayList<>());
    ContentReviewBatch batch=new ContentReviewBatch(3,index->{saving.countDown();assertTrue(finish.await(2,TimeUnit.SECONDS));committed.add(index);},events::add);
    Thread worker=new Thread(batch);worker.start();assertTrue(saving.await(2,TimeUnit.SECONDS));
    batch.cancel();finish.countDown();worker.join(2000);assertFalse(worker.isAlive());
    assertEquals(Collections.singletonList(0),committed);
    ContentReviewBatch.Progress done=events.get(events.size()-1);
    assertTrue(done.finished);assertTrue(done.cancelled);assertEquals(1,done.saved);assertEquals(1,done.processed);
  }
  @Test public void cancelledBeforeStartDoesNotTouchAnyOwner() {
    List<ContentReviewBatch.Progress> events=new ArrayList<>();
    ContentReviewBatch batch=new ContentReviewBatch(3,index->{fail("Cancelled operation must not save");},events::add);
    batch.cancel();batch.run();assertEquals(1,events.size());
    assertTrue(events.get(0).cancelled);assertEquals(0,events.get(0).processed);
  }
  @Test public void duplicateExecutionCannotApplyTheMarkingTwice() {
    List<Integer> calls=new ArrayList<>();ContentReviewBatch batch=new ContentReviewBatch(2,calls::add,progress->{});
    batch.run();try{batch.run();fail("Duplicate execution must be rejected");}catch(IllegalStateException expected){}
    assertEquals(Arrays.asList(0,1),calls);
  }
  @Test public void interruptedOwnerStopsRemainingWorkAndRetainsInterrupt() throws Exception {
    List<Integer> calls=new ArrayList<>();List<ContentReviewBatch.Progress> events=new ArrayList<>();
    ContentReviewBatch batch=new ContentReviewBatch(3,index->{calls.add(index);throw new InterruptedException();},events::add);
    java.util.concurrent.atomic.AtomicBoolean retained=new java.util.concurrent.atomic.AtomicBoolean();
    Thread worker=new Thread(()->{batch.run();retained.set(Thread.currentThread().isInterrupted());});
    worker.start();worker.join(2000);assertFalse(worker.isAlive());
    assertEquals(Collections.singletonList(0),calls);
    assertTrue(retained.get());assertTrue(events.get(events.size()-1).cancelled);assertEquals(1,events.get(events.size()-1).failed);
  }
}
