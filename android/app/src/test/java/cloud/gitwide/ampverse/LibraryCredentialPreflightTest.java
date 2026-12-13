package cloud.gitwide.ampverse;
import java.net.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.concurrent.*;
import org.junit.Test;
import static org.junit.Assert.*;
public class LibraryCredentialPreflightTest {
 private InetAddress privateAddress()throws Exception{for(NetworkInterface network:Collections.list(NetworkInterface.getNetworkInterfaces()))for(InetAddress address:Collections.list(network.getInetAddresses()))if(address instanceof Inet4Address&&address.isSiteLocalAddress()&&!address.isLoopbackAddress())return address;org.junit.Assume.assumeTrue("Private interface needed",false);throw new AssertionError();}
 private List<String> requests(boolean matching)throws Exception{
  List<String> requests=Collections.synchronizedList(new ArrayList<>());ExecutorService worker=Executors.newSingleThreadExecutor();
  try(ServerSocket host=new ServerSocket(0,4,privateAddress())){host.setSoTimeout(800);
   Future<?> serving=worker.submit(()->{try{for(int i=0;i<2;i++)try(Socket socket=host.accept()){
    BufferedReader in=new BufferedReader(new InputStreamReader(socket.getInputStream(),StandardCharsets.UTF_8));StringBuilder request=new StringBuilder();String line;while((line=in.readLine())!=null&&!line.isEmpty())request.append(line).append("\n");requests.add(request.toString());String body=request.toString().startsWith("GET /api/status ")?LibraryDiscoveryTest.status(matching?"s":"wrong","l").toString():"{}";byte[] bytes=body.getBytes(StandardCharsets.UTF_8);socket.getOutputStream().write(("HTTP/1.1 200 OK\r\nContent-Length: "+bytes.length+"\r\nConnection: close\r\n\r\n").getBytes(StandardCharsets.US_ASCII));socket.getOutputStream().write(bytes);
   }}catch(SocketTimeoutException expected){}catch(Exception e){throw new RuntimeException(e);}});
   PlaylistSyncHttp http=new PlaylistSyncHttp("http://"+host.getInetAddress().getHostAddress()+":"+host.getLocalPort(),"secret","s","l");
   try{http.snapshot();if(!matching)fail("Forwarded secret to different authority");}catch(IOException expected){if(matching)throw expected;assertTrue(expected.getMessage().contains("password was not sent"));}
   serving.get(5,TimeUnit.SECONDS);return requests;
  }finally{worker.shutdownNow();}
 }
 @Test public void wrongAuthorityReceivesOnlyAnonymousRead()throws Exception{List<String> requests=requests(false);assertEquals(1,requests.size());assertTrue(requests.get(0).startsWith("GET /api/status "));assertFalse(requests.get(0).toLowerCase(Locale.ROOT).contains("x-amp-password"));assertFalse(requests.get(0).contains("secret"));}
 @Test public void matchingAuthorityReadsWithoutControlPassword()throws Exception{List<String> requests=requests(true);assertEquals(2,requests.size());assertFalse(requests.get(0).toLowerCase(Locale.ROOT).contains("x-amp-password"));assertFalse(requests.get(1).toLowerCase(Locale.ROOT).contains("x-amp-password"));assertFalse(requests.get(1).contains("secret"));}
}
