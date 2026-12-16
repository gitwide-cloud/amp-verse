package cloud.gitwide.ampverse;
import java.io.*;import java.net.Proxy;import java.nio.charset.StandardCharsets;import java.util.concurrent.TimeUnit;import java.util.concurrent.atomic.AtomicBoolean;import org.json.*;import okhttp3.*;
/** Public station state subscription; never carries a saved password or retries. */
final class StatusEventStream implements AutoCloseable {
 interface Listener{void state(JSONObject status);void disconnected(String message);default void changes(JSONObject changes){}}
 static final class Cursor {
  final String server,station;String epoch;long revision=-1;
  Cursor(String server,String station){this.server=server;this.station=station;}
  JSONObject accept(String event,JSONObject frame)throws Exception{
   if(frame.optInt("version")!=1||!server.equals(frame.optString("server_id"))||!station.equals(frame.optString("station_id")))throw new IOException("Selected station identity changed. Reconnect explicitly.");
   String nextEpoch=frame.getString("epoch");long next=frame.getLong("revision");if(nextEpoch.isEmpty()||nextEpoch.length()>128||next<0)throw new IOException("Invalid station event revision");
   boolean first=epoch==null;if(first&&!event.equals("ready")||!first&&!event.equals("changed"))throw new IOException("Invalid station event sequence");
   if(!first&&(!epoch.equals(nextEpoch)||next<revision))throw new IOException("This host restarted. Reconnect before controlling it.");
   if(!first&&next==revision)return null;
   JSONObject status=frame.optJSONObject("status");if(first&&status==null)throw new IOException("Station did not provide initial state");
   if(status!=null&&(!server.equals(status.optString("server_id"))||!station.equals(status.optString("station_id"))))throw new IOException("Station snapshot identity changed");
   epoch=nextEpoch;revision=next;return status;
  }
 }
 private static final OkHttpClient HTTP=new OkHttpClient.Builder().proxy(Proxy.NO_PROXY).followRedirects(false).followSslRedirects(false).connectTimeout(5,TimeUnit.SECONDS).readTimeout(0,TimeUnit.MILLISECONDS).build();
 private final String base,server,station;private final Listener listener;private final AtomicBoolean closed=new AtomicBoolean();private volatile Call call;
 StatusEventStream(String base,String server,String station,Listener listener){this.base=base;this.server=server;this.station=station;this.listener=listener;}
 boolean active(){return !closed.get();}
 void start(){Thread reader=new Thread(()->{try{Call pending=HTTP.newCall(new Request.Builder().url(base+"/api/status/events").header("Accept","text/event-stream").build());call=pending;if(closed.get()){pending.cancel();return;}try(Response response=pending.execute()){
   if(response.code()!=200||response.body()==null)throw new IOException(response.code()==404?"Update this host to receive live status.":"Live status unavailable (HTTP "+response.code()+"). Reconnect explicitly.");
   if(!response.header("Content-Type","").startsWith("text/event-stream"))throw new IOException("Update this host to receive live status");
   Cursor cursor=new Cursor(server,station);String event="",data="";try(BufferedReader input=new BufferedReader(new InputStreamReader(response.body().byteStream(),StandardCharsets.UTF_8))){while(!closed.get()){String line=line(input);if(line==null)break;if(line.isEmpty()){if(!data.isEmpty()){JSONObject frame=new JSONObject(data);long before=cursor.revision;JSONObject state=cursor.accept(event,frame);if(state!=null)listener.state(state);if(cursor.revision!=before&&frame.optJSONObject("changes")!=null)listener.changes(frame.getJSONObject("changes"));}event="";data="";}else if(line.startsWith("event:"))event=line.substring(6).trim();else if(line.startsWith("data:")){if(data.length()+line.length()>524288)throw new IOException("Station event exceeds limit");data+=(data.isEmpty()?"":"\n")+line.substring(5).trim();}else if(!line.startsWith(":")&&!line.startsWith("id:"))throw new IOException("Unsupported station event field");}}
  }if(!closed.get())fail("Station disconnected. Reconnect to receive live status.");}catch(Exception error){if(!closed.get())fail(error.getMessage()==null?"Station connection failed.":error.getMessage());}},"AMP station events");reader.setDaemon(true);reader.start();}
 private static String line(BufferedReader in)throws IOException{StringBuilder value=new StringBuilder();for(int ch;(ch=in.read())!=-1;){if(ch=='\n')return value.toString();if(ch!='\r')value.append((char)ch);if(value.length()>524288)throw new IOException("Station event exceeds limit");}return value.length()==0?null:value.toString();}
 private void fail(String message){if(closed.compareAndSet(false,true))listener.disconnected(message);}
 public void close(){closed.set(true);Call pending=call;if(pending!=null)pending.cancel();}
}
