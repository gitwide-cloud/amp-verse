package cloud.gitwide.ampverse;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.util.*;
import org.json.JSONObject;
import java.util.concurrent.*;
import java.io.*;
/** One short broadcast search, never a subnet scan or automatic station join. */
final class CastDiscovery {
    static final int PORT=18787;
    static final byte[] QUERY="AMPVERSE_CAST_DISCOVER_V1".getBytes(StandardCharsets.UTF_8);
    static final class Server {
        final String name,url,id,hostLabel;
        final List<String> paths;
        final boolean fullWebUi;
        Server(String name,String url,String id){this(name,url,id,Collections.singletonList(url));}
        Server(String name,String url,String id,List<String> paths){this(name,url,id,paths,"");}
        Server(String name,String url,String id,List<String> paths,String hostLabel){this(name,url,id,paths,hostLabel,false);}
        Server(String name,String url,String id,List<String> paths,String hostLabel,boolean fullWebUi){this.fullWebUi=fullWebUi;this.name=name;this.url=url;this.id=id;this.paths=paths;this.hostLabel=displayLabel(hostLabel,"Host name unavailable");}
        Server atUrl(String reachable){return new Server(name,reachable,id,paths,hostLabel,fullWebUi);}
        Server mergedWith(Server incoming){List<String> merged=new ArrayList<>(paths);for(String path:incoming.paths)if(merged.size()<9&&!merged.contains(path))merged.add(path);return new Server(name,url,id,merged,incoming.hostLabel.equals("Host name unavailable")?hostLabel:incoming.hostLabel,fullWebUi||incoming.fullWebUi);}
    }
    static Server parse(byte[] data,int size,InetAddress peer)throws Exception {
        JSONObject json=new JSONObject(new String(data,0,size,StandardCharsets.UTF_8));
        int port=json.optInt("port");String id=json.optString("server_id"),station=json.optString("station_id"),name=json.optString("name","AMP Cast");
        if(json.optInt("protocol")!=1||!json.optString("service").equals("amp-cast")||id.isEmpty()||station.isEmpty()||id.length()>256||station.length()>256||port<1||port>65535||name.length()>256)throw new java.io.IOException("Unsupported server reply");
        String primary=new URI("http",null,peer.getHostAddress(),port,null,null,null).toString();
        List<String> paths=new ArrayList<>();paths.add(primary);
        org.json.JSONArray advertised=json.optJSONArray("paths");
        if(advertised!=null)for(int i=0;i<Math.min(8,advertised.length());i++){
            String candidate=advertised.optString(i);
            if(safePath(candidate,port,peer)&&!paths.contains(candidate))paths.add(candidate);
        }
        return new Server(name,primary,id+"/"+station,paths,json.optString("host_label"));
    }
 static String displayLabel(String value,String fallback){String clean=value.replaceAll("[\\p{Cntrl}\\p{Cf}]"," ").trim();if(clean.isEmpty()||clean.length()>100||clean.contains("://")||clean.matches(".*\\b(?:[0-9]{1,3}\\.){3}[0-9]{1,3}\\b.*")||clean.contains("@"))return fallback;return clean;}
    static boolean safePath(String candidate,int port,InetAddress peer){
        try{
            URI uri=new URI(candidate);
            if(!"http".equals(uri.getScheme())||uri.getHost()==null||uri.getPort()!=port||uri.getUserInfo()!=null||uri.getQuery()!=null||uri.getFragment()!=null||!(uri.getPath().isEmpty()||"/".equals(uri.getPath())))return false;
            // Advertisements may contain only IP literals; DNS is never discovery authority.
            String host=uri.getHost();if(!host.matches("[0-9.]+")&&!host.contains(":"))return false;
            InetAddress address=InetAddress.getByName(host);
            return !address.isAnyLocalAddress()&&!address.isMulticastAddress()&&(address.isSiteLocalAddress()||(peer.isLoopbackAddress()&&address.isLoopbackAddress()));
        }catch(Exception error){return false;}
    }
    private static final okhttp3.OkHttpClient PROBE=new okhttp3.OkHttpClient.Builder().proxy(Proxy.NO_PROXY).followRedirects(false).followSslRedirects(false)
        .connectTimeout(700,TimeUnit.MILLISECONDS).readTimeout(700,TimeUnit.MILLISECONDS).callTimeout(1200,TimeUnit.MILLISECONDS).build();
    static boolean fullWebUiStatus(JSONObject status,String identity){JSONObject capabilities=status.optJSONObject("capabilities");return identity.equals(status.optString("server_id")+"/"+status.optString("station_id"))&&"library_server".equals(status.optString("server_role"))&&capabilities!=null&&capabilities.optInt("full_web_ui")==1&&capabilities.optInt("status_events")==1;}
    static String verifiedWebUiUrl(Server server)throws IOException{Server verified=verified(server.url,server);if(verified==null)throw new IOException("Disconnected: server identity changed or is unavailable. Discover again.");if(!verified.fullWebUi)throw new IOException("Unsupported server: update to a change-driven web interface.");return verified.url+"/";}
    private static Server verified(String path,Server server){
        okhttp3.Call call=PROBE.newCall(new okhttp3.Request.Builder().url(path+"/api/status").build());
        try(okhttp3.Response response=call.execute()){
            if(response.code()!=200||response.body()==null)return null;
            try(InputStream input=response.body().byteStream();ByteArrayOutputStream bytes=new ByteArrayOutputStream()){
                byte[] buffer=new byte[2048];int count;
                while((count=input.read(buffer))!=-1){if(Thread.currentThread().isInterrupted()||bytes.size()+count>65536){call.cancel();return null;}bytes.write(buffer,0,count);}
                JSONObject status=new JSONObject(bytes.toString("UTF-8"));if(!server.id.equals(status.optString("server_id")+"/"+status.optString("station_id")))return null;return new Server(server.name,path,server.id,server.paths,server.hostLabel,fullWebUiStatus(status,server.id));
            }
        }catch(Exception error){return null;}
    }
    static List<Server> find()throws Exception {
        Map<String,Server> found=new LinkedHashMap<>();Set<InetAddress> destinations=new HashSet<>();
        destinations.add(InetAddress.getByName("255.255.255.255"));
        destinations.add(InetAddress.getByName("127.0.0.1"));
        for(NetworkInterface network:Collections.list(NetworkInterface.getNetworkInterfaces())) {
            if(!network.isUp()||network.isLoopback())continue;
            for(InterfaceAddress address:network.getInterfaceAddresses())if(address.getBroadcast()!=null)destinations.add(address.getBroadcast());
        }
        try(DatagramSocket socket=new DatagramSocket()) {
            socket.setBroadcast(true);socket.setSoTimeout(200);long until=System.currentTimeMillis()+5000,next=0;
            while(System.currentTimeMillis()<until&&!Thread.currentThread().isInterrupted()) {
                if(System.currentTimeMillis()>=next){for(InetAddress target:destinations){try{socket.send(new DatagramPacket(QUERY,QUERY.length,target,PORT));}catch(java.io.IOException ignored){}}next=System.currentTimeMillis()+1000;}
                byte[] data=new byte[2048];DatagramPacket packet=new DatagramPacket(data,data.length);
                try{socket.receive(packet);Server server=parse(data,packet.getLength(),packet.getAddress());Server old=found.get(server.id);
                    if(old==null&&found.size()<16)found.put(server.id,server);
                    else if(old!=null){found.put(server.id,old.mergedWith(server));}}catch(SocketTimeoutException ignored){}catch(org.json.JSONException|IllegalArgumentException|java.io.IOException ignored){}
            }
        }
        List<Server> reachable=new ArrayList<>();
        ExecutorService probes=Executors.newFixedThreadPool(3);
        try{
            long probeDeadline=System.nanoTime()+TimeUnit.SECONDS.toNanos(5);
            for(Server server:found.values()){
                if(System.nanoTime()>=probeDeadline||Thread.currentThread().isInterrupted())break;
                CompletionService<Server> completed=new ExecutorCompletionService<>(probes);List<Future<Server>> pending=new ArrayList<>();
                for(String path:server.paths)pending.add(completed.submit(()->verified(path,server)));
                try{
                    long until=Math.min(probeDeadline,System.nanoTime()+TimeUnit.SECONDS.toNanos(4));
                    for(int i=0;i<pending.size();i++){
                        long remaining=until-System.nanoTime();if(remaining<=0)break;
                        Future<Server> result=completed.poll(remaining,TimeUnit.NANOSECONDS);if(result==null)break;
                        Server verified=result.get();if(verified!=null){reachable.add(verified);break;}
                    }
                }finally{for(Future<Server> probe:pending)probe.cancel(true);}
            }
        }finally{probes.shutdownNow();}
        return reachable;
    }
}
