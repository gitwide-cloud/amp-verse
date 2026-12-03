package cloud.gitwide.ampverse;

import static org.junit.Assert.*;
import java.util.*;
import org.junit.Test;

public final class PlaybackNotificationGateTest {
  private static final class Clock implements PlaybackNotificationGate.Scheduler {
    long now,due;Runnable task;
    public long now(){return now;}
    public void post(Runnable task,long delay){assertNull("Only one pending update",this.task);this.task=task;due=now+delay;}
    public void remove(Runnable task){if(this.task==task)this.task=null;}
    void advance(long time){
      while(task!=null&&due<=time){now=due;Runnable next=task;task=null;next.run();}
      now=time;
    }
  }

  @Test public void aBurstPublishesTheLatestSourceAndThenStopsScheduling(){
    Clock clock=new Clock();List<String> sent=new ArrayList<>();String[] source={"player"};
    PlaybackNotificationGate gate=new PlaybackNotificationGate(clock,()->sent.add(source[0]));
    gate.request();clock.advance(0);assertEquals(Arrays.asList("player"),sent);
    for(int event=0;event<100;event++){source[0]="deck-a";gate.request();}
    source[0]="deck-b";gate.request();clock.advance(349);assertEquals(1,sent.size());
    clock.advance(350);assertEquals(Arrays.asList("player","deck-b"),sent);assertNull(clock.task);
    clock.advance(10000);assertEquals(2,sent.size());assertNull(clock.task);
  }

  @Test public void sustainedStateChangesStayBelowAndroidsQuota(){
    Clock clock=new Clock();List<Long> times=new ArrayList<>();
    PlaybackNotificationGate gate=new PlaybackNotificationGate(clock,()->times.add(clock.now));
    for(int time=0;time<5000;time+=5){clock.advance(time);gate.request();}
    clock.advance(5500);
    for(int i=1;i<times.size();i++)assertTrue(times.get(i)-times.get(i-1)>=350);
    assertTrue(times.size()<=16);assertNull(clock.task);
  }

  @Test public void reentrantEventsAreDeferredAndCloseCancelsPendingWork(){
    Clock clock=new Clock();int[] calls={0};PlaybackNotificationGate[] gate=new PlaybackNotificationGate[1];
    gate[0]=new PlaybackNotificationGate(clock,()->{calls[0]++;gate[0].request();});
    gate[0].request();clock.advance(0);assertEquals(1,calls[0]);assertEquals(350,clock.due);
    gate[0].close();gate[0].request();clock.advance(1000);assertEquals(1,calls[0]);assertNull(clock.task);
  }
}
