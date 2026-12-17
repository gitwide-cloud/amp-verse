package cloud.gitwide.ampverse;

import java.io.*;
import java.net.Proxy;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;
import okhttp3.*;
import org.json.*;

/** One identity-scoped public push subscription; no control code, polling or retry loop. */
final class LibraryEventStream implements AutoCloseable {
    interface Listener {
        void ready(JSONObject state);
        void changed(JSONObject state, boolean definitionsChanged);
        void disconnected(String message, boolean unsupported);
    }
    static final class Cursor {
        private final String server,library;
        private String epoch;
        private long revision=-1;
        private JSONObject changes;
        Cursor(String server,String library){this.server=server;this.library=library;}
        int accept(String event,JSONObject state)throws Exception {
            if(state.optInt("version")!=1||!server.equals(state.optString("server_id"))||!library.equals(state.optString("library_id")))throw new IOException("Library push identity changed");
            if(!"ready".equals(state.optString("watch_state")))throw new IOException("Library push service is not ready");
            String incoming=state.getString("epoch");long next=state.getLong("revision");JSONObject counters=state.getJSONObject("changes");
            if(incoming.isEmpty()||incoming.length()>100||next<0)throw new IOException("Invalid Library event revision");
            for(String kind:new String[]{"playlists","catalog","preparation","analysis","library"})if(counters.getLong(kind)<0)throw new IOException("Invalid Library event counter");
            if(epoch==null){if(!event.equals("ready"))throw new IOException("Library push did not send its initial state");epoch=incoming;revision=next;changes=new JSONObject(counters.toString());return 2;}
            if(!epoch.equals(incoming)||next<revision)throw new IOException("This server restarted. Reconnect your Library.");
            if(next==revision)return 0;
            boolean definitions=false,any=false;
            for(String kind:new String[]{"playlists","catalog","preparation","analysis","library"}){
                long previous=changes.getLong(kind),current=counters.getLong(kind);
                if(current<previous)throw new IOException("Library event counter moved backwards");
                if(current!=previous)any=true;
                if(current!=previous&&(kind.equals("playlists")||kind.equals("catalog")||kind.equals("library")))definitions=true;
            }
            revision=next;changes=new JSONObject(counters.toString());return any?(definitions?2:1):0;
        }
    }
    private static final OkHttpClient HTTP=new OkHttpClient.Builder().proxy(Proxy.NO_PROXY).followRedirects(false).followSslRedirects(false).retryOnConnectionFailure(false).connectTimeout(5,TimeUnit.SECONDS).readTimeout(0,TimeUnit.MILLISECONDS).build();
    private final AtomicBoolean closed=new AtomicBoolean();
    private final Listener listener;
    private final LibraryDiscovery.Probe probe;
    private final String base,server,library;
    private volatile Call call;
    private volatile boolean ready;
    private volatile JSONObject analysisStamp;
    JSONObject analysisStamp() { return ready() ? analysisStamp : null; }
    LibraryEventStream(String base,String password,String server,String library,Listener listener){this(base,password,server,library,listener,LibraryDiscovery::probe);}
    LibraryEventStream(String base,String password,String server,String library,Listener listener,LibraryDiscovery.Probe probe){this.base=base;this.server=server;this.library=library;this.listener=listener;this.probe=probe;}
    boolean active(){return !closed.get();}
    boolean ready(){return ready&&!closed.get();}
    void start(){
        Thread reader=new Thread(()->{
            try{
                LibraryDiscovery.Host verified=probe.read(base);
                if(!verified.matches(server,library))throw new IOException("Selected Library identity changed; saved password was not sent");
                if(closed.get())return;
                Request.Builder request=new Request.Builder().url(base+"/api/library/events").header("Accept","text/event-stream").header("x-amp-server",server).header("x-amp-library",library);
                Call pending=HTTP.newCall(request.build());call=pending;if(closed.get()){pending.cancel();return;}
                try(Response response=pending.execute()){
                    if(response.code()!=200||response.body()==null){boolean unsupported=response.code()==404||response.code()==426||response.code()==501;fail(unsupported?"Update this server to sync your Library.":"Library connection failed (HTTP "+response.code()+").",unsupported);return;}
                    if(!response.header("Content-Type","").toLowerCase(java.util.Locale.ROOT).startsWith("text/event-stream"))throw new IOException("Server did not provide the required Library push protocol");
                    Cursor cursor=new Cursor(server,library);String event="",data="";
                    try(BufferedReader input=new BufferedReader(new InputStreamReader(response.body().byteStream(),StandardCharsets.UTF_8))){
                        while(!closed.get()){
                            String line=line(input);if(line==null)break;
                            if(line.isEmpty()){
                                if(!data.isEmpty()){
                                    if(!event.equals("ready")&&!event.equals("changed"))throw new IOException("Unsupported Library event type");
                                    JSONObject state=new JSONObject(data);boolean first=!ready;int effect=cursor.accept(event,state);
                                    if (effect != 0) analysisStamp = OfflineAnalysis.stamp(state);
                                    if(first){ready=true;listener.ready(state);}else if(effect!=0)listener.changed(state,effect==2);
                                }
                                event="";data="";
                            }else if(line.startsWith("event:"))event=line.substring(6).trim();
                            else if(line.startsWith("data:")){if(data.length()+line.length()>16384)throw new IOException("Library event exceeds its limit");data+=(data.isEmpty()?"":"\n")+line.substring(5).trim();}
                            else if(!line.startsWith(":")&&!line.startsWith("id:"))throw new IOException("Unsupported Library event field");
                        }
                    }
                }
                if(!closed.get())fail("Library disconnected. Reconnect to continue syncing.",false);
            }catch(Exception error){if(!closed.get())fail(error.getMessage()==null?"Library event connection failed.":error.getMessage(),false);}
        },"AMP Library events");reader.setDaemon(true);reader.start();
    }
    private static String line(BufferedReader reader)throws IOException {
        StringBuilder out=new StringBuilder();int ch;
        while((ch=reader.read())!=-1){if(ch=='\n')return out.toString();if(ch!='\r')out.append((char)ch);if(out.length()>8192)throw new IOException("Library event line exceeds its limit");}
        return out.length()==0?null:out.toString();
    }
    private void fail(String message,boolean unsupported){if(closed.compareAndSet(false,true)){ready=false;listener.disconnected(message,unsupported);}}
    @Override public void close(){closed.set(true);ready=false;Call pending=call;if(pending!=null)pending.cancel();}
}
