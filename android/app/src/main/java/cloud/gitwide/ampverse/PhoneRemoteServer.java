package cloud.gitwide.ampverse;

import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.*;
import java.util.concurrent.*;
import org.json.*;

/** Explicit, bounded LAN control of this installation. No media/file/edit endpoints. */
final class PhoneRemoteServer implements AutoCloseable {
 interface Backend {JSONObject state()throws Exception; JSONArray playlists()throws Exception; void command(JSONObject command)throws Exception; default void command(JSONObject command,long deadline)throws Exception{command(command);}default boolean supportsSongRequests(){return false;}default JSONObject resources(String query)throws Exception{throw new IOException("Song requests are unavailable");}default void close(){}}
 private final PhoneRemoteEvents events;
 private final Backend backend;private final String sourceId;private final String name,password,session=UUID.randomUUID().toString();
 private final ServerSocket http;private final DatagramSocket discovery;
 private final ThreadPoolExecutor clients=new ThreadPoolExecutor(2,2,0,TimeUnit.MILLISECONDS,new ArrayBlockingQueue<>(4),r->{Thread t=new Thread(r,"phone-remote-request");t.setDaemon(true);return t;});
 private final Set<Socket> sockets=ConcurrentHashMap.newKeySet();private volatile boolean closed;
 private final Map<String,JSONObject> replies=new LinkedHashMap<>();
 PhoneRemoteServer(InetAddress bind,int port,int discoveryPort,String name,String password,Backend backend)throws IOException{this(bind,port,discoveryPort,name,password,backend,"");}
 PhoneRemoteServer(InetAddress bind,int port,int discoveryPort,String name,String password,Backend backend,String sourceId)throws IOException{
  if(backend==null||password==null||password.length()>128||password.chars().anyMatch(c->c<32||c==127))throw new IOException("Invalid local control settings");
  this.sourceId=sourceId;this.backend=backend;this.name=CastDiscovery.displayLabel(name,"AMP Verse phone");this.password=password;events=new PhoneRemoteEvents(()->backend.state().put("control",info()));
  http=new ServerSocket();http.setReuseAddress(true);http.bind(new InetSocketAddress(bind,port),4);
  DatagramSocket udp=null;try{if(discoveryPort>0){udp=new DatagramSocket(null);udp.setReuseAddress(false);udp.bind(new InetSocketAddress(bind,discoveryPort));}}catch(IOException error){http.close();clients.shutdownNow();throw error;}discovery=udp;
  Thread accept=new Thread(this::accept,"phone-remote-listener");accept.setDaemon(true);accept.start();if(discovery!=null){Thread announce=new Thread(this::discover,"phone-remote-discovery");announce.setDaemon(true);announce.start();}
 }
 int port(){return http.getLocalPort();}
 private JSONObject info()throws JSONException{return new JSONObject().put("protocol",1).put("service","amp-control").put("name",name).put("session",session).put("source_id",sourceId).put("role","phone").put("password_required",!password.isEmpty()).put("capabilities",new JSONObject().put("basic_remote",true).put("song_requests",backend.supportsSongRequests()).put("events","websocket").put("state_events",1));}
 private static boolean local(InetAddress peer){return peer.isLoopbackAddress()||peer.isSiteLocalAddress()||peer.isLinkLocalAddress();}
 private void accept(){while(!closed)try{Socket socket=http.accept();if(!local(socket.getInetAddress())){socket.close();continue;}socket.setSoTimeout(2500);sockets.add(socket);try{final long deadline=System.nanoTime()+TimeUnit.MILLISECONDS.toNanos(3500);clients.execute(()->serve(socket,deadline));}catch(RejectedExecutionException busy){sockets.remove(socket);socket.close();}}catch(IOException stopped){if(!closed)close();}}
 private void discover(){byte[] packet=new byte[256];long window=0;int count=0;while(!closed)try{DatagramPacket request=new DatagramPacket(packet,packet.length);discovery.receive(request);if(!local(request.getAddress())||request.getLength()!=ControlDiscovery.QUERY.length||!Arrays.equals(Arrays.copyOf(packet,request.getLength()),ControlDiscovery.QUERY))continue;long now=System.nanoTime();if(now-window>TimeUnit.SECONDS.toNanos(1)){window=now;count=0;}if(++count>16)continue;byte[] bytes=info().put("port",port()).toString().getBytes(StandardCharsets.UTF_8);discovery.send(new DatagramPacket(bytes,bytes.length,request.getAddress(),request.getPort()));}catch(Exception stopped){if(!closed)close();}}
 private static String line(InputStream input)throws IOException{ByteArrayOutputStream bytes=new ByteArrayOutputStream();int value;while((value=input.read())!=-1){if(value=='\n'){byte[] data=bytes.toByteArray();if(data.length==0||data[data.length-1]!='\r')throw new IOException("Invalid HTTP line");return new String(data,0,data.length-1,StandardCharsets.US_ASCII);}if(bytes.size()>=4096)throw new IOException("HTTP line too large");bytes.write(value);}throw new EOFException();}
 private boolean host(String value){try{URI uri=new URI("http://"+value);String host=uri.getHost();if(host==null||uri.getUserInfo()!=null||uri.getRawQuery()!=null||uri.getRawFragment()!=null||!uri.getPath().isEmpty()||uri.getPort()!=port()||(!host.matches("[0-9.]+")&&!host.contains(":")))return false;InetAddress address=InetAddress.getByName(host);if(address.isAnyLocalAddress()||!local(address))return false;return address.isLoopbackAddress()||NetworkInterface.getByInetAddress(address)!=null;}catch(Exception error){return false;}}
 private void serve(Socket socket,long deadline){boolean upgraded=false;try{try{InputStream input=new RequestInput(socket,deadline);String[] first=line(input).split(" ");if(first.length!=3||!first[2].equals("HTTP/1.1")){reply(socket,400,new JSONObject().put("error","Invalid request"));return;}Map<String,String> headers=new HashMap<>();int size=0;for(int i=0;;i++){String line=line(input);if(line.isEmpty())break;if(i>=24||(size+=line.length())>8192)throw new IOException("Headers too large");int colon=line.indexOf(':');if(colon<=0)throw new IOException("Invalid header");String key=line.substring(0,colon).toLowerCase(Locale.ROOT);if(headers.put(key,line.substring(colon+1).trim())!=null)throw new IOException("Duplicate header");}
   if(!host(headers.getOrDefault("host",""))||headers.containsKey("origin")||headers.containsKey("transfer-encoding")||headers.getOrDefault("sec-fetch-site","").equalsIgnoreCase("cross-site")){reply(socket,403,error("Cross-site control is unavailable"));return;}
   if(first[0].equals("GET")&&first[1].equals("/api/v1/identity")&&headers.getOrDefault("content-length","0").equals("0")){reply(socket,200,info());return;}
   boolean requirePairing=password.isEmpty();
   if(!requirePairing&&!MessageDigest.isEqual(password.getBytes(StandardCharsets.UTF_8),headers.getOrDefault("x-amp-password","").getBytes(StandardCharsets.UTF_8))){reply(socket,401,error("Control password required"));return;}
   String resourcePrefix="/api/v1/resources?scope=all&limit=25&q=";boolean resourceQuery=first[1].startsWith(resourcePrefix);String path=resourceQuery?"/api/v1/resources":first[1];if(!path.startsWith("/api/v1/")||path.contains("?")||path.contains("#")){reply(socket,404,error("No such control route"));return;}
   if(!path.equals("/api/v1/info")&&!session.equals(headers.get("x-amp-session"))){reply(socket,409,error("Host session changed. Connect again."));return;}
   if(first[0].equals("GET")){
    if(!headers.getOrDefault("content-length","0").equals("0")){reply(socket,400,error("Unexpected request body"));return;}
    java.security.PublicKey peer=requirePairing?PeerControlTrust.authorize(headers,"GET",first[1],
            path.equals("/api/v1/info")?"":session,new byte[0]):null;
    if(requirePairing&&peer==null){reply(socket,403,error("Pair both devices with the same server to use Remote."));return;}
    if(path.equals("/api/v1/events")){
     if(events.accept(socket,headers,()->!requirePairing||PeerControlTrust.stillPaired(headers.get("x-amp-device"),peer)))upgraded=true;
     else reply(socket,503,error("Source event subscription unavailable"));
    }else if(path.equals("/api/v1/info"))reply(socket,200,info());else if(path.equals("/api/v1/state"))reply(socket,200,backend.state().put("control",info()));else if(resourceQuery&&backend.supportsSongRequests()){String query=URLDecoder.decode(first[1].substring(resourcePrefix.length()),"UTF-8");if(query.length()>256)throw new IOException("Search is too long");reply(socket,200,backend.resources(query).put("session",session));}else if(path.equals("/api/v1/playlists"))reply(socket,200,new JSONObject().put("session",session).put("playlists",backend.playlists()));else reply(socket,404,error("No such read route"));return;
   }
   if(!first[0].equals("POST")||!path.equals("/api/v1/command")){reply(socket,405,error("No such control action"));return;}
   if(!headers.getOrDefault("content-type","").split(";",2)[0].trim().equalsIgnoreCase("application/json")){reply(socket,415,error("JSON required"));return;}
   int length;try{length=Integer.parseInt(headers.getOrDefault("content-length","-1"));}catch(NumberFormatException invalid){length=-1;}if(length<1||length>4096){reply(socket,413,error("Control request too large"));return;}
   byte[] body=new byte[length];for(int at=0;at<length;){int got=input.read(body,at,length-at);if(got<0)throw new EOFException();at+=got;}
   if(requirePairing&&PeerControlTrust.authorize(headers,"POST",first[1],session,body)==null){
    reply(socket,403,error("Pair both devices with the same server to use Remote."));return;
   }
   JSONObject command=new JSONObject(new String(body,StandardCharsets.UTF_8));validate(command);if(command.optString("action").equals("request_song")&&!backend.supportsSongRequests())throw new IOException("This host does not support song requests");
   synchronized(replies){String id=command.getString("id"),fingerprint=command.toString();JSONObject prior=replies.get(id);if(prior!=null){if(!prior.getString("request").equals(fingerprint)){reply(socket,409,error("Command identity reused"));return;}reply(socket,200,new JSONObject().put("id",id).put("ok",true));return;}if(System.nanoTime()>=deadline){reply(socket,408,error("Source request expired; playback was kept"));return;}backend.command(command,deadline);replies.put(id,new JSONObject().put("request",fingerprint));if(replies.size()>128)replies.remove(replies.keySet().iterator().next());reply(socket,200,new JSONObject().put("id",id).put("ok",true));changed();}
  }catch(Exception error){try{reply(socket,400,error("Control rejected: "+(error.getMessage()==null?"request unavailable":error.getMessage())));}catch(Exception ignored){}}}catch(Exception ignored){}finally{sockets.remove(socket);if(!upgraded)try{socket.close();}catch(IOException ignored){}}}
 static void validate(JSONObject c)throws Exception{
  String id=c.optString("id"),action=c.optString("action");if(id.isEmpty()||id.length()>128)throw new IOException("Command identity required");Set<String> fields=new HashSet<>(Arrays.asList("id","action"));
  switch(action){case "play":case "pause":case "stop": fields.add("deck");if(c.has("deck")&&!c.optString("deck").equals("auto"))throw new IOException("Only current source controls are available");break;
   case "request_song":fields.add("song");fields.add("within");String song=c.optString("song");Object within=c.opt("within");if(song.isEmpty()||song.length()>2048||!(within instanceof Number)||((Number)within).doubleValue()!=c.optInt("within")||c.optInt("within")<1||c.optInt("within")>5)throw new IOException("Choose a library song and a 1-5 song request window");break;
   case "player_next":break;
   case "auto_dj":fields.add("enabled");if(!(c.opt("enabled") instanceof Boolean))throw new IOException("Auto Mix state required");break;
   case "mix_next":fields.add("immediate");if(!c.optBoolean("immediate"))throw new IOException("Explicit Mix now required");break;
   case "adjust_volume":fields.add("delta");double delta=c.getDouble("delta");if(!Double.isFinite(delta)||Math.abs(delta)>.2)throw new IOException("Volume step is out of range");break;
   case "load_playlist":case "load_smart_playlist":fields.add("playlist");fields.add("execution");String list=c.optString("playlist");if(list.isEmpty()||list.length()>512)throw new IOException("Playlist required");if(c.has("execution")&&!c.optString("execution").equals("load_only"))throw new IOException("Unsupported playlist operation");break;
   default:throw new IOException("Only basic source controls are available");
  }for(Iterator<String> keys=c.keys();keys.hasNext();)if(!fields.contains(keys.next()))throw new IOException("Unsupported control field");
 }
 private static JSONObject error(String message)throws JSONException{return new JSONObject().put("ok",false).put("error",message);}
 private static void reply(Socket socket,int status,JSONObject body)throws IOException{byte[] bytes=body.toString().getBytes(StandardCharsets.UTF_8);OutputStream output=socket.getOutputStream();output.write(("HTTP/1.1 "+status+" Reply\r\nContent-Type: application/json\r\nContent-Length: "+bytes.length+"\r\nCache-Control: no-store\r\nConnection: close\r\nX-Content-Type-Options: nosniff\r\n\r\n").getBytes(StandardCharsets.US_ASCII));output.write(bytes);output.flush();}
 void changed(){if(!closed)events.changed();}
 @Override public void close(){closed=true;events.close();try{backend.close();}catch(RuntimeException ignored){}try{http.close();}catch(IOException ignored){}if(discovery!=null)discovery.close();for(Socket socket:sockets)try{socket.close();}catch(IOException ignored){}clients.shutdownNow();}
}
