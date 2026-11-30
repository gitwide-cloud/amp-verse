package cloud.gitwide.ampverse;
import java.io.*;
import java.net.Proxy;
import java.util.concurrent.TimeUnit;
import okhttp3.*;
import org.json.*;
/** A saved credential is never sent before a fresh anonymous identity response. */
final class PrivateLibraryIdentity {
 private static final OkHttpClient PUBLIC=new OkHttpClient.Builder().proxy(Proxy.NO_PROXY).followRedirects(false).followSslRedirects(false).retryOnConnectionFailure(false).connectTimeout(5,TimeUnit.SECONDS).readTimeout(5,TimeUnit.SECONDS).callTimeout(10,TimeUnit.SECONDS).build();
 static void verify(HttpUrl base,String server,String library)throws IOException {
  HttpUrl identity=base.newBuilder().encodedPath("/api/status").query(null).build();
  try(Response response=PUBLIC.newCall(new Request.Builder().url(identity).get().build()).execute()){
   if(response.code()!=200||response.body()==null)throw new IOException("Library identity unavailable; saved password was not sent");
   ByteArrayOutputStream bytes=new ByteArrayOutputStream();try(InputStream input=response.body().byteStream()){byte[] buffer=new byte[1024];int n;while((n=input.read(buffer))!=-1){if(bytes.size()+n>65536)throw new IOException("Library identity response exceeded its bound");bytes.write(buffer,0,n);}}
   JSONObject value=new JSONObject(bytes.toString("UTF-8"));
   if(!server.equals(value.optString("server_id"))||!library.equals(value.optString("library_id")))throw new IOException("Library identity changed; saved password was not sent");
  }catch(JSONException invalid){throw new IOException("Invalid Library identity; saved password was not sent",invalid);}
 }
}
