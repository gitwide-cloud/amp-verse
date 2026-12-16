package cloud.gitwide.ampverse;

import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.concurrent.*;
import org.w3c.dom.*;
import javax.xml.parsers.DocumentBuilderFactory;

/** One user-requested discovery scan and explicit AVTransport commands; no background polling. */
final class DlnaOutput {
    static final class Receiver {
        final String name,service;final URL control;
        Receiver(String name,String service,URL control){this.name=name;this.service=service;this.control=control;}
    }
    static List<Receiver> discover()throws Exception {
        Map<String,URL> locations=new LinkedHashMap<>();long end=System.nanoTime()+java.util.concurrent.TimeUnit.SECONDS.toNanos(4);
        try(DatagramSocket socket=new DatagramSocket()){
            byte[] query=("M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\nST: urn:schemas-upnp-org:device:MediaRenderer:1\r\n\r\n").getBytes(StandardCharsets.US_ASCII);
            socket.send(new DatagramPacket(query,query.length,InetAddress.getByName("239.255.255.250"),1900));
            while(locations.size()<32){long left=end-System.nanoTime();if(left<=0)break;socket.setSoTimeout((int)Math.max(1,left/1_000_000));byte[] bytes=new byte[8192];DatagramPacket reply=new DatagramPacket(bytes,bytes.length);
                try{socket.receive(reply);}catch(SocketTimeoutException finished){break;}
                if(!reply.getAddress().isSiteLocalAddress()&&!reply.getAddress().isLinkLocalAddress())continue;
                for(String line:new String(bytes,0,reply.getLength(),StandardCharsets.US_ASCII).split("\r?\n"))if(line.toLowerCase(Locale.ROOT).startsWith("location:")){
                    try{URL url=new URL(line.substring(9).trim());if(valid(url)&&InetAddress.getByName(url.getHost()).equals(reply.getAddress()))locations.put(url.toString(),url);}catch(Exception invalid){}
                }
            }
        }
        List<Receiver> result=new ArrayList<>();Set<String> seen=new HashSet<>();long descriptionsEnd=System.nanoTime()+java.util.concurrent.TimeUnit.SECONDS.toNanos(8);
        for(URL url:locations.values()){if(System.nanoTime()>descriptionsEnd||Thread.currentThread().isInterrupted())break;try{Receiver receiver=description(url,request(url,null,null));if(receiver!=null&&seen.add(receiver.control.toString()))result.add(receiver);}catch(Exception unavailable){}}
        return result;
    }
    static boolean valid(URL url)throws Exception{return "http".equals(url.getProtocol())&&url.getUserInfo()==null&&(InetAddress.getByName(url.getHost()).isSiteLocalAddress()||InetAddress.getByName(url.getHost()).isLinkLocalAddress());}
    static Receiver description(URL location,String xml)throws Exception {
        String normalized=xml.toLowerCase(Locale.ROOT);if(normalized.contains("<!doctype")||normalized.contains("<!entity"))throw new IOException("Unsupported device description");
        DocumentBuilderFactory factory=DocumentBuilderFactory.newInstance();factory.setNamespaceAware(true);factory.setExpandEntityReferences(false);
        Document document=factory.newDocumentBuilder().parse(new org.xml.sax.InputSource(new StringReader(xml)));
        String name=value(document,"friendlyName");NodeList services=document.getElementsByTagNameNS("*","service");
        for(int i=0;i<services.getLength();i++){Element service=(Element)services.item(i);String type=value(service,"serviceType");if(!type.matches("urn:schemas-upnp-org:service:AVTransport:[1-9][0-9]?"))continue;
            String base=value(document,"URLBase");URL control=new URL(base.isEmpty()?location:new URL(base),value(service,"controlURL"));
            if(!valid(control)||!InetAddress.getByName(location.getHost()).equals(InetAddress.getByName(control.getHost())))throw new IOException("Receiver control address changed");
            return new Receiver(name.isEmpty()?location.getHost():name,type,control);
        }return null;
    }
    private static String value(Node node,String name){NodeList nodes=node instanceof Document?((Document)node).getElementsByTagNameNS("*",name):((Element)node).getElementsByTagNameNS("*",name);return nodes.getLength()==0?"":nodes.item(0).getTextContent().trim();}
    static void play(Receiver receiver,String url)throws Exception{
        command(receiver,"SetAVTransportURI","<CurrentURI>"+escape(url)+"</CurrentURI><CurrentURIMetaData></CurrentURIMetaData>");
        command(receiver,"Play","<Speed>1</Speed>");
    }
    record Result(Receiver receiver,String error) {}
    interface Starter {void start(Receiver receiver,String url)throws Exception;}

    static List<Result> playGroup(Map<Receiver,String> receivers,Starter starter)throws InterruptedException{
        ExecutorService starts=Executors.newFixedThreadPool(Math.max(1,Math.min(receivers.size(),4)));
        try{
            List<Callable<Result>> actions=new ArrayList<>();
            for(var entry:receivers.entrySet())actions.add(()->{
                Receiver receiver=entry.getKey();
                try{starter.start(receiver,entry.getValue());return new Result(receiver,null);}
                catch(Exception error){
                    String message=error.getMessage();
                    return new Result(receiver,message==null||message.isBlank()?"Receiver did not respond":message);
                }
            });
            List<Result> results=new ArrayList<>();
            for(Future<Result> result:starts.invokeAll(actions)){
                try{results.add(result.get());}
                catch(ExecutionException failure){throw new IllegalStateException("Could not start the receiver",failure.getCause());}
            }
            return results;
        }finally{starts.shutdownNow();}
    }

    static void stop(Receiver receiver)throws Exception{command(receiver,"Stop","");}
    private static String escape(String text){return text.replace("&","&amp;").replace("<","&lt;").replace(">","&gt;").replace("\"","&quot;").replace("'","&apos;");}
    private static void command(Receiver receiver,String action,String arguments)throws Exception{
        String body="<?xml version=\"1.0\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body><u:"+action+" xmlns:u=\""+escape(receiver.service)+"\"><InstanceID>0</InstanceID>"+arguments+"</u:"+action+"></s:Body></s:Envelope>";
        request(receiver.control,receiver.service+"#"+action,body);
    }
    private static String request(URL url,String action,String body)throws Exception{
        if(!valid(url))throw new IOException("Choose a receiver on your local network");
        HttpURLConnection connection=(HttpURLConnection)url.openConnection(Proxy.NO_PROXY);connection.setInstanceFollowRedirects(false);connection.setConnectTimeout(2000);connection.setReadTimeout(3000);
        try{if(body!=null){connection.setRequestMethod("POST");connection.setRequestProperty("SOAPACTION","\""+action+"\"");connection.setRequestProperty("Content-Type","text/xml; charset=\"utf-8\"");connection.setDoOutput(true);try(OutputStream out=connection.getOutputStream()){out.write(body.getBytes(StandardCharsets.UTF_8));}}
            if(connection.getResponseCode()!=200)throw new IOException("Receiver rejected "+(action==null?"discovery":action.substring(action.indexOf('#')+1))+" ("+connection.getResponseCode()+")");
            try(InputStream in=connection.getInputStream();ByteArrayOutputStream out=new ByteArrayOutputStream()){byte[] bytes=new byte[2048];int count;while((count=in.read(bytes))!=-1){if(out.size()+count>262144)throw new IOException("Receiver response is too large");out.write(bytes,0,count);}return out.toString("UTF-8");}
        }finally{connection.disconnect();}
    }
}
