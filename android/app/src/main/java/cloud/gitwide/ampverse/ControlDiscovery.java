package cloud.gitwide.ampverse;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.util.*;
import org.json.JSONObject;
/** One short broadcast search, never a subnet scan or automatic station join. */
final class ControlDiscovery {
    static final int PORT=18790;
    static final int MAX_SERVERS=16;
    private static final long PROBE_BUDGET=java.util.concurrent.TimeUnit.SECONDS.toNanos(8);
    static final byte[] QUERY="AMPVERSE_CONTROL_DISCOVER_V1".getBytes(StandardCharsets.UTF_8);
    static final class Server {
        final String name,url,id;
        final boolean passwordRequired;
        Server(String name,String url,String id,boolean passwordRequired){this.name=name;this.url=url;this.id=id;this.passwordRequired=passwordRequired;}
    }
    static Server parse(byte[] data,int size,InetAddress peer)throws Exception {
        JSONObject json=new JSONObject(new String(data,0,size,StandardCharsets.UTF_8));
        int port=json.optInt("port");String id=json.optString("session"),session=json.optString("session"),name=json.optString("name","AMP Verse");
        if(json.optInt("protocol")!=1||!json.optString("service").equals("amp-control")||id.isEmpty()||session.isEmpty()||port<1||port>65535||name.length()>256)throw new java.io.IOException("Unsupported server reply");
        return new Server(name,"http://"+peer.getHostAddress()+":"+port,id,json.optBoolean("password_required"));
    }
    static String verifiedHostName(JSONObject info,String discoverySession,String discoveryName){
        String label=info.optString("name");
        if(label.isEmpty()&&info.optString("session").equals(discoverySession)&&discoveryName!=null)label=discoveryName;
        return CastDiscovery.displayLabel(label,"Connected computer");
    }
    /** Public metadata consistency only; this does not authenticate a peer. */
    static JSONObject verifiedRecord(JSONObject info,String base,String expected)throws Exception {
        String id=info.optString("source_id"),name=info.optString("name","AMP Verse player");
        if(info.optInt("protocol")!=1||!"amp-control".equals(info.optString("service"))||id.isEmpty()||id.length()>256||id.chars().anyMatch(Character::isISOControl)||name.length()>256||!expected.isEmpty()&&!id.equals(expected))throw new java.io.IOException("Remote player identity changed or needs an update");
        return new JSONObject().put("id",id).put("base",base).put("kind","control").put("name",name).put("capabilities",new JSONObject().put("remote",true).put("player",true).put("dj",true)).put("password_required",info.optBoolean("password_required"));
    }
    interface Probe {JSONObject read(Server server)throws Exception;}
    static void remember(Map<String,Server> found,Server server){
        if(found.size()<MAX_SERVERS)found.putIfAbsent(server.id,server);
    }
    static List<JSONObject> verify(List<Server> hosts,Probe probe)throws Exception {
        return verify(hosts,probe,System::nanoTime);
    }
    static List<JSONObject> verify(List<Server> hosts,Probe probe,java.util.function.LongSupplier clock)throws Exception {
        List<JSONObject> records=new ArrayList<>();long start=clock.getAsLong();int admitted=0;
        for(Server host:hosts){
            if(Thread.currentThread().isInterrupted())throw new InterruptedException("Server discovery interrupted");
            if(admitted>=MAX_SERVERS||clock.getAsLong()-start>=PROBE_BUDGET)break;
            admitted++;
            try{records.add(probe.read(host));}
            catch(java.io.IOException unavailable){if(Thread.currentThread().isInterrupted())throw unavailable;}
            catch(org.json.JSONException|IllegalArgumentException|java.net.URISyntaxException malformed){}
        }
        return records;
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
                try{socket.receive(packet);Server server=parse(data,packet.getLength(),packet.getAddress());remember(found,server);}catch(SocketTimeoutException ignored){}catch(org.json.JSONException|IllegalArgumentException|java.io.IOException ignored){}
            }
        }
        return new ArrayList<>(found.values());
    }
}
