package com.btfviewer.eclipse.resources;

import java.io.BufferedInputStream;
import java.io.BufferedOutputStream;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.net.URI;
import java.net.URLEncoder;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.RejectedExecutionException;

import org.eclipse.core.resources.IFile;
import org.eclipse.core.runtime.FileLocator;
import org.eclipse.core.runtime.Path;
import org.osgi.framework.Bundle;

import com.btfviewer.eclipse.BTFViewerPlugin;

/**
 * Loopback-only server for the single-file viewer and streamed trace.
 *
 * The browser keeps the viewer's settings and marks by address and port. So all
 * editors share one listener, on the same port each time Eclipse runs; a token
 * in the path tells the editors apart.
 */
public final class ViewerResourceServer implements AutoCloseable {
    private static final long MAX_TRACE_BYTES = 256L * 1024 * 1024;
    /** The next ports are for the case that another program, or a second Eclipse, has it. */
    private static final int FIRST_PORT = 28735;
    private static final int PORT_COUNT = 20;

    private static final Map<String, ViewerResourceServer> OPEN_EDITORS = new ConcurrentHashMap<>();
    private static ServerSocket listener;
    private static ExecutorService executor;

    private final Bundle bundle;
    private final TraceSource trace;
    private final String token = UUID.randomUUID().toString();
    private final int port;
    private final Set<Socket> activeSockets = ConcurrentHashMap.newKeySet();
    private boolean closed;

    public ViewerResourceServer(Bundle bundle, IFile trace) throws IOException {
        this(bundle, workspaceTrace(trace));
    }

    public ViewerResourceServer(Bundle bundle, java.nio.file.Path trace) throws IOException {
        this(bundle, localTrace(trace));
    }

    private ViewerResourceServer(Bundle bundle, TraceSource trace) throws IOException {
        this.bundle = bundle;
        this.trace = trace;
        this.port = listen();
        OPEN_EDITORS.put(token, this);
    }

    /** Start the shared listener unless it runs already, and return its port. */
    private static synchronized int listen() throws IOException {
        if (listener == null) {
            ServerSocket server = bind();
            ExecutorService workers = Executors.newCachedThreadPool(runnable -> {
                Thread thread = new Thread(runnable, "BTFViewer-resource-server");
                thread.setDaemon(true);
                return thread;
            });
            listener = server;
            executor = workers;
            workers.execute(() -> acceptLoop(server, workers));
        }
        return listener.getLocalPort();
    }

    private static ServerSocket bind() throws IOException {
        InetAddress loopback = InetAddress.getByAddress(new byte[] { 127, 0, 0, 1 });
        for (int candidate = FIRST_PORT; candidate < FIRST_PORT + PORT_COUNT; candidate++) {
            try {
                return new ServerSocket(candidate, 16, loopback);
            } catch (IOException taken) {
                // Try the next one.
            }
        }
        return new ServerSocket(0, 16, loopback);
    }

    /** Stop the shared listener when the plug-in stops. */
    public static synchronized void shutdown() {
        if (listener == null) return;
        try { listener.close(); } catch (IOException ignored) {}
        executor.shutdownNow();
        listener = null;
        executor = null;
    }

    public URI viewerUri() {
        return uri("/viewer/" + token + "/index.html");
    }

    public URI traceUri() {
        String name = URLEncoder.encode(trace.name(), StandardCharsets.UTF_8).replace("+", "%20");
        return uri("/trace/" + token + "/" + name);
    }

    private URI uri(String path) {
        return URI.create("http://127.0.0.1:" + port + path);
    }

    private static void acceptLoop(ServerSocket server, ExecutorService workers) {
        while (!server.isClosed()) {
            try {
                Socket socket = server.accept();
                try {
                    workers.execute(() -> serve(socket));
                } catch (RejectedExecutionException stopped) {
                    socket.close();
                }
            } catch (IOException error) {
                if (!server.isClosed()) {
                    BTFViewerPlugin.log("The embedded viewer resource server stopped unexpectedly.", error);
                }
            }
        }
    }

    /** Remember the socket so that close() can end the transfer; false if the editor is closed. */
    private synchronized boolean register(Socket socket) {
        if (!closed) activeSockets.add(socket);
        return !closed;
    }

    private static void serve(Socket socket) {
        ViewerResourceServer editor = null;
        try (socket;
             InputStream rawIn = new BufferedInputStream(socket.getInputStream());
             OutputStream out = new BufferedOutputStream(socket.getOutputStream())) {
            socket.setSoTimeout(10_000);
            String requestLine = readLine(rawIn);
            String line;
            do { line = readLine(rawIn); } while (line != null && !line.isEmpty());
            if (requestLine == null) return;
            String[] parts = requestLine.split(" ", 3);
            if (parts.length < 2 || !(parts[0].equals("GET") || parts[0].equals("HEAD"))) {
                sendStatus(out, 405, "Method Not Allowed");
                return;
            }
            boolean head = parts[0].equals("HEAD");
            String path = URI.create(parts[1]).getPath();
            String[] segments = path.split("/", 4);
            editor = segments.length == 4 ? OPEN_EDITORS.get(segments[2]) : null;
            if (editor == null || !editor.register(socket)) {
                sendStatus(out, 404, "Not Found");
                return;
            }
            editor.respond(out, path, head);
        } catch (Exception ignored) {
            // Browser cancellation and editor disposal commonly close the socket mid-response.
        } finally {
            if (editor != null) editor.activeSockets.remove(socket);
        }
    }

    private void respond(OutputStream out, String path, boolean head) throws Exception {
        if (path.equals("/viewer/" + token + "/index.html")) {
            var entry = bundle.getEntry("web/btf_viewer.html");
            if (entry == null) {
                sendStatus(out, 500, "Viewer asset missing");
                return;
            }
            try (InputStream content = FileLocator.openStream(bundle, new Path("web/btf_viewer.html"), false)) {
                sendStream(out, content, "text/html; charset=utf-8", head);
            }
        } else if (path.startsWith("/trace/" + token + "/")) {
            if (trace.size() > MAX_TRACE_BYTES) {
                sendStatus(out, 413, "Trace exceeds the 256 MB limit");
                return;
            }
            try (InputStream content = trace.opener().open()) {
                sendStream(out, content, "application/octet-stream", head,
                        MAX_TRACE_BYTES);
            }
        } else {
            sendStatus(out, 404, "Not Found");
        }
    }

    private static void sendStream(OutputStream out, InputStream content, String contentType,
            boolean head) throws IOException {
        sendStream(out, content, contentType, head, Long.MAX_VALUE);
    }

    private static void sendStream(OutputStream out, InputStream content, String contentType,
            boolean head, long maxBytes) throws IOException {
        writeHeaders(out, 200, "OK", contentType, -1);
        if (!head) {
            byte[] buffer = new byte[64 * 1024];
            long total = 0;
            int count;
            while ((count = content.read(buffer)) != -1) {
                total += count;
                if (total > maxBytes) {
                    throw new IOException("Trace exceeded the configured byte limit while streaming");
                }
                out.write((Integer.toHexString(count) + "\r\n").getBytes(StandardCharsets.US_ASCII));
                out.write(buffer, 0, count);
                out.write("\r\n".getBytes(StandardCharsets.US_ASCII));
            }
            out.write("0\r\n\r\n".getBytes(StandardCharsets.US_ASCII));
        }
        out.flush();
    }

    private static void sendStatus(OutputStream out, int code, String reason) throws IOException {
        byte[] body = reason.getBytes(StandardCharsets.UTF_8);
        writeHeaders(out, code, reason, "text/plain; charset=utf-8", body.length);
        out.write(body);
        out.flush();
    }

    private static void writeHeaders(OutputStream out, int code, String reason, String type,
            long contentLength)
            throws IOException {
        String headers = "HTTP/1.1 " + code + " " + reason + "\r\n"
                + "Content-Type: " + type + "\r\n"
                + (contentLength >= 0 ? "Content-Length: " + contentLength + "\r\n"
                        : "Transfer-Encoding: chunked\r\n")
                + "Cache-Control: no-store\r\n"
                + "X-Content-Type-Options: nosniff\r\n"
                + "Connection: close\r\n\r\n";
        out.write(headers.getBytes(StandardCharsets.US_ASCII));
    }

    private static String readLine(InputStream in) throws IOException {
        StringBuilder value = new StringBuilder();
        int ch;
        while ((ch = in.read()) >= 0) {
            if (ch == '\n') break;
            if (ch != '\r') value.append((char) ch);
            if (value.length() > 8192) throw new IOException("HTTP line too long");
        }
        return ch < 0 && value.isEmpty() ? null : value.toString();
    }

    private static TraceSource workspaceTrace(IFile trace) {
        var location = trace.getLocation();
        File local = location == null ? null : location.toFile();
        return new TraceSource(trace.getName(), local, trace::getContents);
    }

    private static TraceSource localTrace(java.nio.file.Path trace) throws IOException {
        java.nio.file.Path local = trace.toAbsolutePath().normalize();
        if (!Files.isRegularFile(local) || !Files.isReadable(local)) {
            throw new IOException("Trace is not a readable local file: " + local);
        }
        java.nio.file.Path fileName = local.getFileName();
        String name = fileName == null ? local.toString() : fileName.toString();
        return new TraceSource(name, local.toFile(), () -> Files.newInputStream(local));
    }

    @FunctionalInterface
    private interface TraceOpener {
        InputStream open() throws Exception;
    }

    private record TraceSource(String name, File local, TraceOpener opener) {
        long size() {
            return local == null ? -1 : local.length();
        }
    }

    @Override
    public synchronized void close() {
        closed = true;
        OPEN_EDITORS.remove(token);
        for (Socket socket : activeSockets) {
            try { socket.close(); } catch (IOException ignored) {}
        }
        activeSockets.clear();
    }
}
