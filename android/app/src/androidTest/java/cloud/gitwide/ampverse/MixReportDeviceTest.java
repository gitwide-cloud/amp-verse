package cloud.gitwide.ampverse;

import android.content.*;
import androidx.test.ext.junit.runners.AndroidJUnit4;
import androidx.test.platform.app.InstrumentationRegistry;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.UUID;
import java.util.concurrent.*;
import java.util.concurrent.atomic.AtomicReference;
import org.json.*;
import org.junit.Test;
import org.junit.runner.RunWith;
import static org.junit.Assert.*;

@RunWith(AndroidJUnit4.class)
public class MixReportDeviceTest {
    private void await(CountDownLatch latch)throws Exception {assertTrue("Report worker did not finish",latch.await(15,TimeUnit.SECONDS));}
    private PhoneMixReports open(Context context)throws Exception {
        PhoneMixReports reports=new PhoneMixReports(context);CountDownLatch ready=new CountDownLatch(1);
        reports.onChanged(()->{if(reports.ready())ready.countDown();});await(ready);return reports;
    }
    private void close(PhoneMixReports reports)throws Exception {CountDownLatch closed=new CountDownLatch(1);reports.close(closed::countDown);await(closed);}
    private JSONObject record(int n)throws Exception {
        JSONObject song=new JSONObject().put("id","song-"+n).put("title","Song "+n).put("artist","Test").put("path","file:///fixture-"+n+".wav");
        return new JSONObject().put("id","mix-"+n).put("timestamp_ms",n).put("phase","active").put("outgoing",song).put("incoming",song)
            .put("style","Steady").put("selection_reason","Test order").put("entry_seconds",0.).put("exit_seconds",30.)
            .put("target_energy",6.).put("outgoing_energy",6.).put("incoming_energy",6.)
            .put("outgoing_gain_db",0.).put("incoming_gain_db",0.).put("candidates",new JSONArray()).put("flag",JSONObject.NULL);
    }
    @Test public void realStorageKeepsTenMixesAndTwoFlagsAfterWorkerRestart()throws Exception {
        Context base=InstrumentationRegistry.getInstrumentation().getTargetContext();
        File fixture=new File(base.getCacheDir(),"mix-report-test-"+UUID.randomUUID());
        Context isolated=new ContextWrapper(base){@Override public File getFilesDir(){return fixture;}};
        PhoneMixReports first=open(isolated);
        try{
            for(int n=0;n<10;n++){assertTrue(first.record(record(n)));assertTrue(first.end("mix-"+n,"completed",32.,6.));}
            assertTrue(first.flag("mix-2","beats_off"));assertTrue(first.flag("mix-9",null));
        }finally{close(first);}
        PhoneMixReports restarted=open(isolated);
        try{
            assertEquals("mix-9",restarted.lastId());CountDownLatch exported=new CountDownLatch(1);
            AtomicReference<File> file=new AtomicReference<>();AtomicReference<String> error=new AtomicReference<>();
            restarted.export(false,(result,failure)->{file.set(result);error.set(failure);exported.countDown();});await(exported);
            assertNull(error.get());JSONArray rows=new JSONObject(new String(Files.readAllBytes(file.get().toPath()),StandardCharsets.UTF_8)).getJSONArray("records");
            assertEquals(2,rows.length());assertEquals("mix-2",rows.getJSONObject(0).getString("id"));assertEquals("completed",rows.getJSONObject(0).getString("phase"));
            assertEquals("beats_off",rows.getJSONObject(0).getJSONObject("flag").getString("reason"));
            JSONObject history=new JSONObject(new String(Files.readAllBytes(new File(fixture,"mixreports/history.json").toPath()),StandardCharsets.UTF_8));
            assertEquals(10,history.getJSONArray("records").length());
        }finally{close(restarted);}
    }
}
