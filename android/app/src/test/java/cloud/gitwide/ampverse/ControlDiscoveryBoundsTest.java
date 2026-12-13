package cloud.gitwide.ampverse;

import java.util.*;
import java.util.concurrent.atomic.*;
import org.json.*;
import org.junit.Test;
import static org.junit.Assert.*;

public class ControlDiscoveryBoundsTest {
    private static ControlDiscovery.Server host(int n){return new ControlDiscovery.Server("Player "+n,"http://127.0.0.1:"+(9000+n),"session-"+n,false);}
    private static List<ControlDiscovery.Server> hosts(){List<ControlDiscovery.Server> rows=new ArrayList<>();for(int n=0;n<20;n++)rows.add(host(n));return rows;}
    @Test public void collectionIsBoundedAndKeepsEarlierCandidate(){
        Map<String,ControlDiscovery.Server> rows=new LinkedHashMap<>();ControlDiscovery.Server first=host(0);
        ControlDiscovery.remember(rows,first);ControlDiscovery.remember(rows,new ControlDiscovery.Server("Later","http://127.0.0.1:9999",first.id,false));
        for(ControlDiscovery.Server row:hosts())ControlDiscovery.remember(rows,row);
        assertEquals(16,rows.size());assertSame(first,rows.get(first.id));
    }
    @Test public void verificationSkipsUnavailableAndMalformedCandidates()throws Exception {
        AtomicInteger reads=new AtomicInteger();List<JSONObject> records=ControlDiscovery.verify(hosts(),host->{int n=reads.getAndIncrement();if(n==0)throw new java.io.IOException("Unavailable");if(n==1)throw new JSONException("Unsupported response");if(n==2)throw new IllegalArgumentException("Invalid identity");return new JSONObject().put("id",host.id);},()->0);
        assertEquals(16,reads.get());assertEquals(13,records.size());assertEquals("session-3",records.get(0).getString("id"));
    }
    @Test public void noProbeIsAdmittedAfterBudget()throws Exception {
        AtomicLong clock=new AtomicLong();AtomicInteger reads=new AtomicInteger();
        List<JSONObject> records=ControlDiscovery.verify(hosts(),host->{reads.incrementAndGet();clock.addAndGet(4_000_000_000L);return new JSONObject();},clock::get);
        assertEquals(2,reads.get());assertEquals(2,records.size());
    }
    @Test public void interruptionAndUnexpectedFailuresStillSurface()throws Exception {
        Thread.currentThread().interrupt();try{assertThrows(InterruptedException.class,()->ControlDiscovery.verify(hosts(),host->new JSONObject(),()->0));}finally{Thread.interrupted();}
        assertThrows(IllegalStateException.class,()->ControlDiscovery.verify(hosts(),host->{throw new IllegalStateException("Programming failure");},()->0));
    }
    @Test public void publicRecordValidatesBeforeRegistryPersistence()throws Exception {
        JSONObject info=new JSONObject().put("protocol",1).put("service","amp-control").put("source_id","player").put("name","Desktop");
        assertEquals("player",ControlDiscovery.verifiedRecord(info,"http://127.0.0.1:8790","player").getString("id"));
        assertThrows(java.io.IOException.class,()->ControlDiscovery.verifiedRecord(info,"http://127.0.0.1:8790","other"));
        info.put("name",String.join("",Collections.nCopies(257,"x")));
        assertThrows(java.io.IOException.class,()->ControlDiscovery.verifiedRecord(info,"http://127.0.0.1:8790","player"));
    }
}
