package cloud.gitwide.ampverse;
import org.junit.Test;
import static org.junit.Assert.*;
import org.json.*;
import java.io.*;
import java.nio.file.*;
import java.security.MessageDigest;
import java.util.*;
public class OfflineDownloadCheckpointTest {
 private static final String SELECTION="a".repeat(64);
 private static String hex(byte[] bytes){StringBuilder out=new StringBuilder();for(byte b:bytes)out.append(String.format(Locale.ROOT,"%02x",b&255));return out.toString();}
 private static void add(OfflineDownloadCheckpoint saved,int n)throws Exception{String path="song"+n+".wav",name="track-"+OfflineDownloadCheckpoint.hash(path)+".wav";byte[] bytes=new byte[1024];Arrays.fill(bytes,(byte)n);Files.write(new File(saved.stage,name).toPath(),bytes);JSONObject item=new JSONObject().put("file",name).put("bytes",bytes.length).put("sha256",hex(MessageDigest.getInstance("SHA-256").digest(bytes)));saved.record(path,item,new JSONArray());saved.progress(n+1);}
 @Test public void fourCompletedFilesSurviveReopeningAndOnlyUnverifiedAudioIsDiscarded()throws Exception{
  File root=Files.createTempDirectory("offline-resume-").toFile(),pointer=new File(root,"index/list.json");OfflineDownloadCheckpoint first=OfflineDownloadCheckpoint.open(root,pointer,SELECTION,6);for(int n=0;n<4;n++)add(first,n);
  File unfinished=new File(first.stage,"track-"+OfflineDownloadCheckpoint.hash("unfinished.wav")+".wav");Files.write(unfinished.toPath(),new byte[]{1,2});
  OfflineDownloadCheckpoint reopened=OfflineDownloadCheckpoint.open(root,pointer,SELECTION,6);assertEquals(first.stage,reopened.stage);assertEquals(4,reopened.items(()->false).size());assertEquals(4,OfflineDownloadCheckpoint.progress(root,pointer).getInt("count"));assertFalse(unfinished.exists());
  Files.write(new File(first.stage,"track-"+OfflineDownloadCheckpoint.hash("song2.wav")+".wav").toPath(),new byte[1024]);assertEquals("A corrupted audio copy must not be reused",3,reopened.items(()->false).size());
  OfflineDownloadCheckpoint.discard(root,pointer);
 }
 @Test public void changedPlaylistDoesNotSilentlyReplaceOrDiscardItsPartialCopy()throws Exception{
  File root=Files.createTempDirectory("offline-identity-").toFile(),pointer=new File(root,"index/list.json");OfflineDownloadCheckpoint original=OfflineDownloadCheckpoint.open(root,pointer,SELECTION,6);add(original,0);
  try{OfflineDownloadCheckpoint.open(root,pointer,"b".repeat(64),6);fail();}catch(IOException expected){assertTrue(expected.getMessage().contains("playlist changed"));}
  assertEquals(1,original.items(()->false).size());OfflineDownloadCheckpoint.discard(root,pointer);
 }
 @Test public void discardAndPublicationCleanupNeverTouchOtherAudio()throws Exception{
  File root=Files.createTempDirectory("offline-isolation-").toFile(),pointer=new File(root,"index/list.json"),retained=new File(root,"previous-copy.wav");Files.write(retained.toPath(),new byte[]{9});OfflineDownloadCheckpoint interrupted=OfflineDownloadCheckpoint.open(root,pointer,SELECTION,6);add(interrupted,0);OfflineDownloadCheckpoint.discard(root,pointer);assertTrue(retained.exists());assertFalse(interrupted.stage.exists());
  OfflineDownloadCheckpoint complete=OfflineDownloadCheckpoint.open(root,pointer,SELECTION,1);add(complete,0);File published=new File(root,"library-completed");Files.move(complete.stage.toPath(),published.toPath());complete.finish(published);assertFalse(pointer.exists());assertFalse(new File(published,".resume").exists());assertEquals(1,published.listFiles((d,n)->n.startsWith("track-")).length);assertTrue(retained.exists());
 }
 @Test public void pointerCannotEscapeTheDownloadRoot()throws Exception{
  File root=Files.createTempDirectory("offline-path-").toFile(),pointer=new File(root,"index.json");Files.write(pointer.toPath(),new JSONObject().put("folder","../other-audio").put("count",4).put("total",6).toString().getBytes(java.nio.charset.StandardCharsets.UTF_8));
  try{OfflineDownloadCheckpoint.discard(root,pointer);fail();}catch(IOException expected){assertTrue(expected.getMessage().contains("folder is invalid"));}
 }
}
