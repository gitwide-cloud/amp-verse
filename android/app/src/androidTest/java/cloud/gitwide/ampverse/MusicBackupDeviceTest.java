package cloud.gitwide.ampverse;

import android.content.Context;
import android.net.Uri;
import androidx.media3.common.MediaItem;
import androidx.test.platform.app.InstrumentationRegistry;
import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.*;
import org.json.*;
import org.junit.Test;
import static org.junit.Assert.*;

/** Real phone file reads and exact HTTP transfer; does not start any audio. */
public class MusicBackupDeviceTest {
 private static byte[] wav(short value){java.nio.ByteBuffer b=java.nio.ByteBuffer.allocate(1644).order(java.nio.ByteOrder.LITTLE_ENDIAN);b.put(new byte[]{82,73,70,70}).putInt(1636).put(new byte[]{87,65,86,69,102,109,116,32}).putInt(16).putShort((short)1).putShort((short)1).putInt(8000).putInt(16000).putShort((short)2).putShort((short)16).put(new byte[]{100,97,116,97}).putInt(1600);for(int i=0;i<800;i++)b.putShort(value);return b.array();}
 private static void run(Context c,JSONObject access,java.util.function.BooleanSupplier wanted,PlaylistSyncMusic.Published done)throws Exception{
  java.lang.reflect.Method method=PlaylistSyncMusic.class.getDeclaredMethod("run",Context.class,JSONObject.class,java.util.function.BooleanSupplier.class,PlaylistSyncMusic.Published.class);method.setAccessible(true);
  try{method.invoke(null,c,access,wanted,done);}catch(java.lang.reflect.InvocationTargetException error){throw (Exception)error.getCause();}
 }
 @Test public void originalsAreBackedUpOnceCachedAndRecheckedWhenChanged()throws Exception{
  Context c=InstrumentationRegistry.getInstrumentation().getTargetContext();
  String old=CatalogStore.get(c,"library");File cache=new File(c.getNoBackupFilesDir(),"music-backup-state.json");byte[] oldCache=cache.isFile()?java.nio.file.Files.readAllBytes(cache.toPath()):null;
  File audio=new File(c.getFilesDir(),"audio");audio.mkdirs();File source=new File(audio,"music-backup-fixture.wav");assertFalse(source.exists());
  byte[] original=wav((short)1),changed=wav((short)2);assertEquals(original.length,changed.length);
  Set<String> stored=ConcurrentHashMap.newKeySet();AtomicInteger uploads=new AtomicInteger(),requests=new AtomicInteger();AtomicReference<Throwable> failure=new AtomicReference<>();AtomicReference<String> actualServer=new AtomicReference<>("first-server");
  try(ServerSocket server=new ServerSocket(0,16,InetAddress.getByName("127.0.0.1"))){
   server.setSoTimeout(15000);
   Thread service=new Thread(()->{try{for(int n=0;n<11;n++)try(Socket socket=server.accept()){
    socket.setSoTimeout(10000);BufferedReader reader=new BufferedReader(new InputStreamReader(socket.getInputStream(),StandardCharsets.ISO_8859_1));String line=reader.readLine();assertNotNull(line);
    Map<String,String> headers=new HashMap<>();String header;while(!(header=reader.readLine()).isEmpty()){String[] pair=header.split(":",2);headers.put(pair[0].toLowerCase(Locale.ROOT),pair[1].trim());}
    if(line.startsWith("GET /api/status ")){
     assertFalse("Public identity probe must withhold credentials",headers.containsKey("x-amp-password"));
     byte[] body=new JSONObject().put("server_id",actualServer.get()).put("library_id","shared-library").toString().getBytes(StandardCharsets.UTF_8);
     socket.getOutputStream().write(("HTTP/1.1 200 OK\r\nContent-Length: "+body.length+"\r\nConnection: close\r\n\r\n").getBytes(StandardCharsets.US_ASCII));socket.getOutputStream().write(body);continue;
    }
    assertEquals("fixture-password",headers.get("x-amp-password"));assertEquals("shared-library",headers.get("x-amp-library"));String serverId=headers.get("x-amp-server");assertTrue(serverId.equals("first-server")||serverId.equals("second-server"));
    int length=Integer.parseInt(headers.getOrDefault("content-length","0"));char[] raw=new char[length];int offset=0;while(offset<length){int got=reader.read(raw,offset,length-offset);assertTrue(got>0);offset+=got;}
    String hash;
    if(line.startsWith("POST /api/library/ingest/lookup ")){JSONObject query=new JSONObject(new String(raw));hash=query.getString("sha256");}
    else{assertTrue("Only immutable ingestion endpoint may receive audio",line.startsWith("PUT /api/library/ingest/"));byte[] bytes=new String(raw).getBytes(StandardCharsets.ISO_8859_1);hash=String.format(Locale.ROOT,"%064x",new java.math.BigInteger(1,MessageDigest.getInstance("SHA-256").digest(bytes)));assertTrue(line.contains(hash));assertEquals(bytes.length,Long.parseLong(headers.get("x-amp-content-size")));assertEquals("wav",headers.get("x-amp-extension"));stored.add(hash);uploads.incrementAndGet();}
    requests.incrementAndGet();byte[] body=new JSONObject().put("present",stored.contains(hash)).put("sha256",hash).put("server_id",serverId).put("library_id","shared-library").put("relative_path","AMP Imports/"+hash+".wav").put("analysis_queued",false).put("analysis_state",serverId.equals("first-server")?"done":"failed").toString().getBytes(StandardCharsets.UTF_8);
    socket.getOutputStream().write(("HTTP/1.1 200 OK\r\nContent-Length: "+body.length+"\r\nConnection: close\r\n\r\n").getBytes(StandardCharsets.US_ASCII));socket.getOutputStream().write(body);
   }}catch(Throwable error){failure.set(error);}});service.start();
   try{
    java.nio.file.Files.write(source.toPath(),original);LibraryStore.write(c,LibraryStore.snapshot(c),Collections.singletonList(new MediaItem.Builder().setMediaId("fixture").setUri(Uri.fromFile(source)).build()));
    JSONObject access=new JSONObject().put("base","http://127.0.0.1:"+server.getLocalPort()).put("password","fixture-password").put("server_id","first-server").put("library_id","shared-library");
    List<String> mappings=new ArrayList<>();String owner=PlaybackService.owner();
    run(c,access,()->true,(path,id,title)->mappings.add(path));assertEquals(1,uploads.get());assertEquals(1,mappings.size());assertArrayEquals(original,java.nio.file.Files.readAllBytes(source.toPath()));
    run(c,access,()->true,(path,id,title)->fail("Fresh unchanged cache should not rewrite mappings"));assertEquals(2,requests.get());assertEquals(1,uploads.get());
    actualServer.set("second-server");access.put("server_id","second-server");run(c,access,()->true,(path,id,title)->mappings.add(path));assertEquals(1,uploads.get());assertEquals(mappings.get(0),mappings.get(1));
    java.nio.file.Files.write(source.toPath(),changed);assertTrue(source.setLastModified(System.currentTimeMillis()+2000));run(c,access,()->true,(path,id,title)->mappings.add(path));assertEquals(2,uploads.get());assertNotEquals(mappings.get(1),mappings.get(2));
    actualServer.set("replacement-server");assertTrue(source.setLastModified(System.currentTimeMillis()+4000));
    try{run(c,access,()->true,(path,id,title)->fail("Replacement host cannot publish mappings"));fail("Replacement host must be rejected");}catch(IOException expected){}
    assertEquals("No private request reached the replacement host",5,requests.get());
    try{run(c,access,()->false,(path,id,title)->fail("Cancelled backup cannot publish mappings"));fail("Cancellation must stop backup");}catch(IOException expected){}
    assertArrayEquals(changed,java.nio.file.Files.readAllBytes(source.toPath()));assertEquals(owner,PlaybackService.owner());service.join(16000);assertFalse(service.isAlive());if(failure.get()!=null)throw new AssertionError(failure.get());
   }finally{server.close();service.join(2000);}
  }finally{CatalogStore.put(c,"library",old==null?"[]":old);source.delete();if(oldCache==null)new android.util.AtomicFile(cache).delete();else java.nio.file.Files.write(cache.toPath(),oldCache);}
 }
 @Test public void oneSyncCompletesMoreThanEightOriginalsWithoutWaitingForAnotherEvent()throws Exception{
  Context c=InstrumentationRegistry.getInstrumentation().getTargetContext();String old=CatalogStore.get(c,"library");File cache=new File(c.getNoBackupFilesDir(),"music-backup-state.json");byte[] oldCache=cache.isFile()?java.nio.file.Files.readAllBytes(cache.toPath()):null;
  List<File> files=new ArrayList<>();List<MediaItem> songs=new ArrayList<>();AtomicInteger lookups=new AtomicInteger();AtomicReference<Throwable> failure=new AtomicReference<>();
  try(ServerSocket server=new ServerSocket(0,16,InetAddress.getByName("127.0.0.1"))){
   server.setSoTimeout(10000);Thread service=new Thread(()->{try{for(int n=0;n<34;n++)try(Socket socket=server.accept()){
    socket.setSoTimeout(3000);BufferedReader reader=new BufferedReader(new InputStreamReader(socket.getInputStream(),StandardCharsets.UTF_8));String line=reader.readLine(),header;Map<String,String> headers=new HashMap<>();while((header=reader.readLine())!=null&&!header.isEmpty()){String[] pair=header.split(":",2);headers.put(pair[0].toLowerCase(Locale.ROOT),pair[1].trim());}
    JSONObject response=new JSONObject().put("server_id","batch-server").put("library_id","batch-library");
    if(line.startsWith("GET /api/status ")){assertFalse(headers.containsKey("x-amp-password"));}
    else{assertTrue("Backed-up originals must not upload again",line.startsWith("POST /api/library/ingest/lookup "));assertEquals("secret",headers.get("x-amp-password"));int length=Integer.parseInt(headers.get("content-length"));char[] body=new char[length];for(int offset=0;offset<length;){int count=reader.read(body,offset,length-offset);assertTrue(count>0);offset+=count;}String hash=new JSONObject(new String(body)).getString("sha256");response.put("present",true).put("sha256",hash).put("relative_path","Already stored/"+hash+".wav");lookups.incrementAndGet();}
    byte[] body=response.toString().getBytes(StandardCharsets.UTF_8);OutputStream out=socket.getOutputStream();out.write(("HTTP/1.1 200 OK\r\nContent-Length: "+body.length+"\r\nConnection: close\r\n\r\n").getBytes(StandardCharsets.US_ASCII));out.write(body);out.flush();
   }}catch(Throwable error){if(!server.isClosed())failure.set(error);}},"Finite backup fixture");service.start();
   try{
    File directory=new File(c.getFilesDir(),"audio");directory.mkdirs();for(int n=0;n<17;n++){File file=File.createTempFile("finite-backup-",".wav",directory);files.add(file);java.nio.file.Files.write(file.toPath(),wav((short)(100+n)));songs.add(new MediaItem.Builder().setMediaId("batch-"+n).setUri(Uri.fromFile(file)).build());}
    LibraryStore.write(c,LibraryStore.snapshot(c),songs);JSONObject access=new JSONObject().put("base","http://127.0.0.1:"+server.getLocalPort()).put("password","secret").put("server_id","batch-server").put("library_id","batch-library");List<String> mappings=new ArrayList<>();String owner=PlaybackService.owner();run(c,access,()->true,(path,id,title)->mappings.add(path));
    assertEquals("The finite task must not stop at the old eight-file batch boundary",17,mappings.size());assertEquals(17,lookups.get());service.join(3000);assertFalse(service.isAlive());assertNull(failure.get());server.close();
    run(c,access,()->true,(path,id,title)->fail("Unchanged receipts must need neither a new mapping nor a new request"));assertEquals(17,lookups.get());assertEquals(owner,PlaybackService.owner());
   }finally{server.close();service.join(3000);}
  }finally{CatalogStore.put(c,"library",old==null?"[]":old);for(File file:files)file.delete();if(oldCache==null)new android.util.AtomicFile(cache).delete();else java.nio.file.Files.write(cache.toPath(),oldCache);}
 }

}
