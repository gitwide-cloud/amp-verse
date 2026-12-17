package cloud.gitwide.ampverse;

import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.*;
import org.junit.Test;
import static org.junit.Assert.*;

public class PlaylistSyncHttpTest {
    private String failedSnapshot(int status, String body) throws Exception {
        try (ServerSocket listener = new ServerSocket(0, 1, InetAddress.getLoopbackAddress())) {
            ExecutorService worker = Executors.newSingleThreadExecutor();
            try {
                Future<?> served = worker.submit(() -> {
                    try (Socket socket = listener.accept()) {
                        BufferedReader in = new BufferedReader(new InputStreamReader(socket.getInputStream(), StandardCharsets.UTF_8));
                        String line;
                        while ((line = in.readLine()) != null && !line.isEmpty()) {}
                        byte[] bytes = body.getBytes(StandardCharsets.UTF_8);
                        OutputStream out = socket.getOutputStream();
                        out.write(("HTTP/1.1 " + status + " Error\r\nContent-Type: application/json\r\nContent-Length: " + bytes.length + "\r\nConnection: close\r\n\r\n").getBytes(StandardCharsets.US_ASCII));
                        out.write(bytes); out.flush();
                    } catch (IOException e) { throw new UncheckedIOException(e); }
                });
                String message;
                try {
                    new PlaylistSyncHttp("http://127.0.0.1:" + listener.getLocalPort(), "", "old-server", "library").snapshot();
                    throw new AssertionError("Failed request must not return a snapshot");
                } catch (IOException e) { message = e.getMessage(); }
                served.get(5, TimeUnit.SECONDS);
                return message;
            } finally { worker.shutdownNow(); }
        }
    }
    @Test public void snapshotOmitsControlCodeAndExplicitWriteKeepsIt() throws Exception {
        try(ServerSocket listener=new ServerSocket(0,3,InetAddress.getLoopbackAddress())) {
            listener.setSoTimeout(5000);
            ExecutorService worker=Executors.newSingleThreadExecutor();
            try {
                Future<java.util.List<String>> served=worker.submit(()->{
                    java.util.List<String> requests=new java.util.ArrayList<>();
                    for(int n=0;n<3;n++)try(Socket socket=listener.accept()) {
                        socket.setSoTimeout(5000);
                        BufferedReader in=new BufferedReader(new InputStreamReader(socket.getInputStream(),StandardCharsets.UTF_8));
                        StringBuilder headers=new StringBuilder();String line;int length=0;
                        while((line=in.readLine())!=null&&!line.isEmpty()) {
                            headers.append(line).append("\n");
                            if(line.toLowerCase(java.util.Locale.ROOT).startsWith("content-length:"))length=Integer.parseInt(line.substring(15).trim());
                        }
                        for(int i=0;i<length;i++)if(in.read()<0)throw new EOFException();
                        requests.add(headers.toString().toLowerCase(java.util.Locale.ROOT));
                        socket.getOutputStream().write("HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}".getBytes(StandardCharsets.US_ASCII));
                    }
                    return requests;
                });
                String base="http://127.0.0.1:"+listener.getLocalPort();
                PlaylistSyncHttp client=new PlaylistSyncHttp(base,"fixture-control","server","library",address->new LibraryDiscovery.Host(address,"server","library","Fixture",true));
                assertEquals(200,client.request("/api/sync/v1/playlists",null).code);
                assertEquals(200,client.request("/api/sync/v1/playlist-operations",new org.json.JSONObject()).code);
                PlaylistSyncHttp paired=new PlaylistSyncHttp(base,"","server","library");
                assertEquals(200,paired.put("/api/sync/v1/playlists/normal_saved/visibility",new org.json.JSONObject().put("visibility","private")).code);
                java.util.List<String> requests=served.get(5,TimeUnit.SECONDS);
                assertFalse(requests.get(0).contains("x-amp-password"));
                assertTrue(requests.get(0).contains("x-amp-server: server"));
                assertTrue(requests.get(1).contains("x-amp-password: fixture-control"));
                assertTrue(requests.get(2).startsWith("put /api/sync/v1/playlists/normal_saved/visibility "));
                assertFalse(requests.get(2).contains("x-amp-password"));
            } finally {worker.shutdownNow();}
        }
    }
    @Test public void stalePairingHasReconnectInstructionsInsteadOfPrivateCodeDemand() throws Exception {
        String message = failedSnapshot(403, "{\"code\":\"playlist_binding_changed\"}");
        assertTrue(message.contains("pairing changed"));
        assertTrue(message.contains("enable playlist sync again"));
        assertTrue(message.contains("Local edits are retained"));
        assertFalse(message.contains("private access code"));
    }
    @Test public void accessDenialAndServiceFailureRemainDistinct() throws Exception {
        String denied = failedSnapshot(403, "{\"code\":\"playlist_access_denied\"}");
        assertTrue(denied.contains("access denied"));
        assertTrue(denied.contains("paired"));
        assertFalse(denied.contains("access code"));
        assertTrue(failedSnapshot(503, "{}").contains("HTTP 503"));
    }
}
