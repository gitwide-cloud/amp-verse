package cloud.gitwide.ampverse;

import static org.junit.Assert.*;

import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.*;
import java.util.concurrent.atomic.*;
import okhttp3.*;
import okio.Timeout;
import org.junit.Test;

public final class PhoneLiveHttpTransportTest {
  @Test public void pairedReceiverUsesItsOwnRoutesWithoutManagementCredentials() throws Exception {
    java.util.List<Request> requests = new java.util.ArrayList<>();
    OkHttpClient client = new OkHttpClient.Builder().addInterceptor(chain -> {
      Request request = chain.request();
      requests.add(request);
      String path = request.url().encodedPath();
      boolean first = path.endsWith("/start");
      return new Response.Builder().request(request).protocol(Protocol.HTTP_1_1)
          .code(first ? 200 : 204).message("Fixture").header("x-amp-live-next-sequence", "1")
          .body(ResponseBody.create(null, first ? "{\"session\":\"paired-token\",\"next_sequence\":0,\"upload_sequence\":true,\"guarded_resume\":true}" : ""))
          .build();
    }).build();
    PhoneLiveHttpTransport transport = new PhoneLiveHttpTransport("http://127.0.0.1:8787", "fixture-code",
        new PhoneLiveSession.Identity("server", "station", "library"), client, true);
    transport.start(null);
    assertEquals(1L, transport.upload("paired-token", 0, new byte[]{4, 2}));
    transport.stop("paired-token");
    assertEquals(3, requests.size());
    assertEquals("/api/receiver/start", requests.get(0).url().encodedPath());
    assertEquals("/api/receiver/audio", requests.get(1).url().encodedPath());
    assertEquals("/api/receiver/stop", requests.get(2).url().encodedPath());
    for (Request request : requests) {
      assertNull(request.header("x-amp-password"));
      assertEquals("server", request.header("x-amp-server"));
    }
  }

  static final class PausedCall implements Call {
    final Call delegate;
    final CountDownLatch entered, release;

    PausedCall(Call delegate, CountDownLatch entered, CountDownLatch release) {
      this.delegate = delegate;
      this.entered = entered;
      this.release = release;
    }

    public Request request() {
      return delegate.request();
    }

    public Response execute() throws IOException {
      entered.countDown();
      waitFor(release);
      return delegate.execute();
    }

    public void enqueue(Callback callback) {
      delegate.enqueue(callback);
    }

    public void cancel() {
      delegate.cancel();
    }

    public boolean isExecuted() {
      return delegate.isExecuted();
    }

    public boolean isCanceled() {
      return delegate.isCanceled();
    }

    public Timeout timeout() {
      return delegate.timeout();
    }

    public Call clone() {
      return delegate.clone();
    }
  }

  static void waitFor(CountDownLatch gate) throws IOException {
    try {
      if (!gate.await(2, TimeUnit.SECONDS)) throw new IOException("Fixture barrier timed out");
    } catch (InterruptedException error) {
      Thread.currentThread().interrupt();
      throw new IOException(error);
    }
  }

  @Test
  public void cancelBeforeCallPublicationPreventsNewRequestsButPermitsOwnedStop() throws Exception {
    cancelledRequestNeverReachesServer(true);
  }

  @Test
  public void cancelAfterPublicationBeforeHttpEngineCreationIsStickyAndPermitsOwnedStop()
      throws Exception {
    cancelledRequestNeverReachesServer(false);
  }

  private void cancelledRequestNeverReachesServer(boolean factoryBarrier) throws Exception {
    ServerSocket server = new ServerSocket(0, 1, InetAddress.getByName("127.0.0.1"));
    server.setSoTimeout(4000);
    AtomicInteger accepted = new AtomicInteger();
    AtomicReference<String> request = new AtomicReference<>(), owner = new AtomicReference<>();
    AtomicReference<Throwable> hostFailure = new AtomicReference<>();
    Thread host =
        new Thread(
            () -> {
              try (Socket socket = server.accept()) {
                accepted.incrementAndGet();
                socket.setSoTimeout(5000);
                BufferedReader input =
                    new BufferedReader(
                        new InputStreamReader(socket.getInputStream(), StandardCharsets.US_ASCII));
                request.set(input.readLine());
                String line;
                while ((line = input.readLine()) != null && !line.isEmpty())
                  if (line.toLowerCase(java.util.Locale.ROOT).startsWith("x-amp-live-session:"))
                    owner.set(line.substring(line.indexOf(':') + 1).trim());
                socket
                    .getOutputStream()
                    .write(
                        "HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n"
                            .getBytes(StandardCharsets.US_ASCII));
                socket.getOutputStream().flush();
              } catch (Throwable error) {
                hostFailure.set(error);
              }
            },
            "owned-cancel-fixture");
    host.setDaemon(true);
    host.start();
    OkHttpClient client =
        new OkHttpClient.Builder()
            .retryOnConnectionFailure(false)
            .callTimeout(5, TimeUnit.SECONDS)
            .build();
    CountDownLatch entered = new CountDownLatch(1), release = new CountDownLatch(1);
    AtomicBoolean first = new AtomicBoolean(true);
    PhoneLiveHttpTransport transport =
        new PhoneLiveHttpTransport(
            "http://127.0.0.1:" + server.getLocalPort(),
            "",
            new PhoneLiveSession.Identity("server", "station", "library"),
            value -> {
              Call actual = client.newCall(value);
              if (first.compareAndSet(true, false)) {
                if (factoryBarrier) {
                  entered.countDown();
                  try {
                    waitFor(release);
                  } catch (IOException error) {
                    throw new IllegalStateException(error);
                  }
                } else return new PausedCall(actual, entered, release);
              }
              return actual;
            });
    ExecutorService worker = Executors.newSingleThreadExecutor();
    try {
      Future<?> start =
          worker.submit(
              () -> {
                try {
                  transport.start(null);
                  fail("Cancelled start succeeded");
                } catch (IOException expected) {
                }
              });
      assertTrue(entered.await(3, TimeUnit.SECONDS));
      transport.abort();
      release.countDown();
      start.get(5, TimeUnit.SECONDS);
      assertEquals("Cancelled start cannot create any connection", 0, accepted.get());
      try {
        transport.upload("owned", 0, new byte[] {1});
        fail("Cancelled upload succeeded");
      } catch (IOException expected) {
      }
      assertEquals("Cancellation stays sticky for subsequent upload", 0, accepted.get());
      transport.stop("owned");
      host.join(6000);
      assertFalse(host.isAlive());
      assertNull(hostFailure.get());
      assertEquals("Only explicit identity-guarded cleanup reaches the host", 1, accepted.get());
      assertEquals("POST /api/live/stop HTTP/1.1", request.get());
      assertEquals("owned", owner.get());
    } finally {
      release.countDown();
      worker.shutdownNow();
      server.close();
      host.join(1000);
      client.dispatcher().executorService().shutdownNow();
      client.connectionPool().evictAll();
    }
  }

  @Test
  public void retryAfterZeroCannotReplayASingleLiveStartClaim() throws Exception {
    ServerSocket server = new ServerSocket(0, 2, InetAddress.getByName("127.0.0.1"));
    server.setSoTimeout(700);
    AtomicInteger requests = new AtomicInteger();
    AtomicReference<Throwable> failure = new AtomicReference<>();
    Thread host =
        new Thread(
            () -> {
              try {
                for (int attempt = 0; attempt < 2; attempt++) {
                  try (Socket socket = server.accept()) {
                    socket.setSoTimeout(2000);
                    BufferedReader input =
                        new BufferedReader(
                            new InputStreamReader(
                                socket.getInputStream(), StandardCharsets.US_ASCII));
                    String request = input.readLine();
                    if (!"POST /api/live/start HTTP/1.1".equals(request))
                      throw new IOException("Unexpected fixture route");
                    String line;
                    while ((line = input.readLine()) != null && !line.isEmpty()) {}
                    requests.incrementAndGet();
                    String response =
                        attempt == 0
                            ? "HTTP/1.1 503 Service Unavailable\r\n"
                                  + "Retry-After: 0\r\n"
                                  + "Content-Length: 0\r\n"
                                  + "Connection: close\r\n\r\n"
                            : "HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n";
                    socket.getOutputStream().write(response.getBytes(StandardCharsets.US_ASCII));
                    socket.getOutputStream().flush();
                  } catch (SocketTimeoutException complete) {
                    break;
                  }
                }
              } catch (Throwable error) {
                failure.set(error);
              }
            },
            "owned-one-shot-fixture");
    host.setDaemon(true);
    host.start();
    try {
      PhoneLiveHttpTransport transport =
          new PhoneLiveHttpTransport(
              "http://127.0.0.1:" + server.getLocalPort(),
              "",
              new PhoneLiveSession.Identity("server", "station", "library"));
      try {
        transport.start(null);
        fail("503 must be reported to the protocol owner");
      } catch (IOException expected) {
      }
      host.join(3000);
      assertFalse(host.isAlive());
      assertNull(failure.get());
      assertEquals(
          "Only the session may retry a live claim, not OkHttp's Retry-After follow-up",
          1,
          requests.get());
    } finally {
      server.close();
      host.join(1000);
    }
  }
}
