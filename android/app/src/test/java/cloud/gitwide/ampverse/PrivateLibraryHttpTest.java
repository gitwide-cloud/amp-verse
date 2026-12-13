package cloud.gitwide.ampverse;
import org.junit.Test;
import static org.junit.Assert.*;
import okhttp3.*;
import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.concurrent.*;
import java.util.concurrent.TimeUnit;
public class PrivateLibraryHttpTest {
 @Test public void songsShareBoundedTransportWithoutAutomaticRetries(){
  String base="http://127.0.0.1:1";
  OkHttpClient first=PrivateLibraryHttp.create(base,"one","server-A","library-A",base+"/api/player/audio?library_id=library-A&path=one.mp3");
  OkHttpClient second=PrivateLibraryHttp.create(base,"two","server-A","library-A",base+"/api/player/metadata?library_id=library-A&path=two.mp3");
  assertSame("Each song must reuse the transport rather than allocate another socket pool",first.connectionPool(),second.connectionPool());
  assertSame(first.dispatcher(),second.dispatcher());assertFalse("A failed selected route must be surfaced, not retried silently",first.retryOnConnectionFailure());
 }
 private static final class Fixture implements AutoCloseable {
  final ServerSocket server;final List<String> requests=Collections.synchronizedList(new ArrayList<>());final ExecutorService worker=Executors.newSingleThreadExecutor();final Future<?> done;
  Fixture(boolean matching)throws Exception{
   server=new ServerSocket(0,4,InetAddress.getLoopbackAddress());server.setSoTimeout(5000);
   done=worker.submit(()->{try{for(int n=0;n<(matching?2:1);n++)try(Socket socket=server.accept()){
    socket.setSoTimeout(5000);BufferedReader in=new BufferedReader(new InputStreamReader(socket.getInputStream(),StandardCharsets.UTF_8));StringBuilder request=new StringBuilder();String line;while((line=in.readLine())!=null&&!line.isEmpty())request.append(line).append("\n");String text=request.toString().toLowerCase(Locale.ROOT);requests.add(text);
    boolean identity=text.startsWith("get /api/status ");if(identity)assertFalse(text.contains("x-amp-password"));
    byte[] body=(identity?"{\"server_id\":\""+(matching?"server-A":"replacement")+"\",\"library_id\":\"library-A\"}":"audio").getBytes(StandardCharsets.UTF_8);
    socket.getOutputStream().write(("HTTP/1.1 200 OK\r\nContent-Length: "+body.length+"\r\nConnection: close\r\n\r\n").getBytes(StandardCharsets.US_ASCII));socket.getOutputStream().write(body);
   }}catch(Exception error){throw new RuntimeException(error);}});
  }
  public void close()throws Exception{server.close();worker.shutdownNow();}
 }
 @Test public void fileReadUsesOnlyExactPrivateResourceHeadersAndNoStationCommand()throws Exception {
  try(Fixture f=new Fixture(true)){
   String base="http://127.0.0.1:"+f.server.getLocalPort(),target=base+"/api/player/audio?library_id=library-A&path=Album%2Fsong.mp3";
   OkHttpClient http=PrivateLibraryHttp.create(base,"private-fixture-code","server-A","library-A",target);
   try(Response response=http.newCall(new Request.Builder().url(target).header("Range","bytes=1-2").header("x-amp-password","private-fixture-code").build()).execute()){assertEquals("audio",response.body().string());}
   f.done.get(5,TimeUnit.SECONDS);assertEquals(2,f.requests.size());assertTrue(f.requests.get(0).startsWith("get /api/status "));assertFalse(f.requests.get(0).contains("private-fixture-code"));String request=f.requests.get(1);assertTrue(request.startsWith("get /api/player/audio?"));assertFalse(request.contains("x-amp-password"));assertFalse(request.contains("private-fixture-code"));assertTrue(request.contains("x-amp-server: server-a"));assertTrue(request.contains("x-amp-library: library-a"));assertTrue(request.contains("range: bytes=1-2"));assertFalse(request.contains("/api/player/play"));assertFalse(http.followRedirects());assertFalse(http.followSslRedirects());
  }
 }
 @Test public void wrongOriginResourceLibraryOrRedirectTargetIsRejectedBeforeNetwork()throws Exception {
  String base="http://127.0.0.1:1",valid=base+"/api/player/audio?library_id=library-A&path=song.mp3";
  for(String target:new String[]{"http://example.invalid/api/player/audio?library_id=library-A&path=song.mp3",base+"/api/status?library_id=library-A",base+"/api/player/audio?library_id=library-B&path=song.mp3"}){
   try{PrivateLibraryHttp.create(base,"secret","server-A","library-A",target).newCall(new Request.Builder().url(target).build()).execute();fail(target);}catch(IOException expected){assertTrue(expected.getMessage().contains("selected authority"));}
  }
  try{PrivateLibraryHttp.create(base,"secret","server-A","library-A",valid).newCall(new Request.Builder().url(base+"/other").build()).execute();fail();}catch(IOException expected){assertTrue(expected.getMessage().contains("selected authority"));}
 }
 @Test public void transferFactoryRejectsWritesBeforeNetwork()throws Exception {
  String base="http://127.0.0.1:1",target=base+"/api/player/audio?library_id=library-A&path=song.mp3";
  try{PrivateLibraryHttp.create(base,"secret","server-A","library-A",target).newCall(new Request.Builder().url(target).post(RequestBody.create(new byte[0],null)).build()).execute();fail();}
  catch(IOException expected){assertTrue(expected.getMessage().contains("selected authority"));}
 }
 @Test public void openLanFileReadAllowsEmptyCredentialWithExactAuthorityHeaders()throws Exception {
  try(Fixture f=new Fixture(true)){
   String base="http://127.0.0.1:"+f.server.getLocalPort(),target=base+"/api/player/audio?library_id=library-A&path=song.mp3";
   try(Response response=PrivateLibraryHttp.create(base,"","server-A","library-A",target).newCall(new Request.Builder().url(target).build()).execute()){assertEquals(200,response.code());}
   f.done.get(5,TimeUnit.SECONDS);assertEquals(2,f.requests.size());String request=f.requests.get(1);assertTrue(request.contains("x-amp-server: server-a"));assertTrue(request.contains("x-amp-library: library-a"));
  }
 }
 @Test public void replacementHostReceivesOnlyAnonymousIdentityRead()throws Exception{
  try(Fixture fixture=new Fixture(false)){
   String base="http://127.0.0.1:"+fixture.server.getLocalPort(),url=base+"/api/player/audio?library_id=library-A&path=song.mp3";
   try{PrivateLibraryHttp.create(base,"saved-secret","server-A","library-A",url).newCall(new Request.Builder().url(url).build()).execute();fail("Replacement host must not receive audio credentials");}
   catch(IOException expected){assertTrue(expected.getMessage().contains("password was not sent"));}
   fixture.done.get(5,TimeUnit.SECONDS);assertEquals(1,fixture.requests.size());assertFalse(fixture.requests.get(0).contains("saved-secret"));assertFalse(fixture.requests.get(0).contains("x-amp-password"));assertTrue(fixture.requests.get(0).startsWith("get /api/status "));
  }
 }
}
