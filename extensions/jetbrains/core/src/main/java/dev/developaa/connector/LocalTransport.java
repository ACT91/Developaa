package dev.developaa.connector;

import java.io.Closeable;
import java.io.IOException;
import java.io.InputStream;
import java.io.InterruptedIOException;
import java.io.OutputStream;
import java.net.UnixDomainSocketAddress;
import java.nio.ByteBuffer;
import java.nio.channels.AsynchronousFileChannel;
import java.nio.channels.Channels;
import java.nio.channels.SocketChannel;
import java.nio.file.Path;
import java.nio.file.StandardOpenOption;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.Future;

/**
 * Local-only connector transport. Windows uses the named pipe through an
 * {@link AsynchronousFileChannel} so blocking reads and writes can proceed
 * concurrently on one pipe handle (synchronous file handles serialize I/O on
 * Windows and block writers behind a pending read). Unix-like systems use a
 * Java 21 Unix domain socket. There is no TCP transport.
 */
public interface LocalTransport extends Closeable {
    InputStream input() throws IOException;

    OutputStream output() throws IOException;

    @Override
    void close();

    static LocalTransport open(String endpoint) throws IOException {
        if (endpoint == null || endpoint.isEmpty()) {
            throw new IOException("Empty local endpoint");
        }
        String osName = System.getProperty("os.name", "");
        if (osName.toLowerCase(java.util.Locale.ROOT).contains("win")) {
            return new WindowsPipeTransport(endpoint);
        }
        return new UnixSocketTransport(endpoint);
    }

    final class WindowsPipeTransport implements LocalTransport {
        private final AsynchronousFileChannel channel;
        private final InputStream input;
        private final OutputStream output;
        private volatile boolean closed;

        WindowsPipeTransport(String endpoint) throws IOException {
            try {
                this.channel = AsynchronousFileChannel.open(
                        Path.of(endpoint),
                        StandardOpenOption.READ,
                        StandardOpenOption.WRITE);
            } catch (RuntimeException error) {
                throw new IOException(
                        "Could not open local named pipe: " + error.getMessage(), error);
            }
            this.input = new InputStream() {
                @Override
                public int read() throws IOException {
                    ByteBuffer single = ByteBuffer.allocate(1);
                    int read = readInto(single);
                    if (read < 0) {
                        return -1;
                    }
                    single.flip();
                    return single.get() & 0xFF;
                }

                @Override
                public int read(byte[] buffer, int offset, int length) throws IOException {
                    if (buffer == null) {
                        throw new NullPointerException();
                    }
                    if (offset < 0 || length < 0 || length > buffer.length - offset) {
                        throw new IndexOutOfBoundsException();
                    }
                    if (length == 0) {
                        return 0;
                    }
                    return readInto(ByteBuffer.wrap(buffer, offset, length));
                }
            };
            this.output = new OutputStream() {
                @Override
                public void write(int value) throws IOException {
                    write(new byte[] {(byte) value}, 0, 1);
                }

                @Override
                public void write(byte[] buffer, int offset, int length) throws IOException {
                    if (buffer == null) {
                        throw new NullPointerException();
                    }
                    if (offset < 0 || length < 0 || length > buffer.length - offset) {
                        throw new IndexOutOfBoundsException();
                    }
                    if (length == 0) {
                        return;
                    }
                    ByteBuffer source = ByteBuffer.wrap(buffer, offset, length);
                    while (source.hasRemaining()) {
                        int written = await(channel.write(source, 0));
                        if (written <= 0) {
                            throw new IOException("Named pipe write made no progress");
                        }
                    }
                }
            };
        }

        private int readInto(ByteBuffer target) throws IOException {
            return await(channel.read(target, 0));
        }

        private static <T> T await(Future<T> future) throws IOException {
            try {
                return future.get();
            } catch (InterruptedException error) {
                Thread.currentThread().interrupt();
                throw new InterruptedIOException("Interrupted while waiting for named pipe I/O");
            } catch (ExecutionException error) {
                Throwable cause = error.getCause();
                if (cause instanceof IOException io) {
                    throw io;
                }
                throw new IOException(
                        cause == null || cause.getMessage() == null
                                ? "Named pipe I/O failed"
                                : cause.getMessage(),
                        cause);
            }
        }

        @Override
        public InputStream input() {
            return input;
        }

        @Override
        public OutputStream output() {
            return output;
        }

        @Override
        public void close() {
            if (closed) {
                return;
            }
            closed = true;
            try {
                channel.close();
            } catch (IOException ignored) {
                // Closing is best-effort and must not hide the primary error.
            }
        }
    }

    final class UnixSocketTransport implements LocalTransport {
        private final SocketChannel channel;
        private final InputStream input;
        private final OutputStream output;

        UnixSocketTransport(String endpoint) throws IOException {
            this.channel = SocketChannel.open(UnixDomainSocketAddress.of(Path.of(endpoint)));
            this.input = Channels.newInputStream(channel);
            this.output = Channels.newOutputStream(channel);
        }

        @Override
        public InputStream input() {
            return input;
        }

        @Override
        public OutputStream output() {
            return output;
        }

        @Override
        public void close() {
            try {
                channel.close();
            } catch (IOException ignored) {
                // Closing is best-effort and must not hide the primary error.
            }
        }
    }
}
