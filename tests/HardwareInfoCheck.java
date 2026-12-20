package jp.nagi.chat;

import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;

// Host test. The SDK jar supplies signatures only; no Android methods are called.
final class HardwareInfoCheck {
    private static void check(Object want, Object actual) {
        if (!Objects.equals(want, actual)) throw new AssertionError(want + " vs " + actual);
    }

    private static void part(Path root, String node, String key, String value) throws IOException {
        Path dir = Files.createDirectory(root.resolve(node));
        dir.toFile().deleteOnExit();
        Files.write(dir.resolve(key), value.getBytes(StandardCharsets.UTF_8)).toFile().deleteOnExit();
    }

    public static void main(String[] args) throws IOException {
        check("Qualcomm SM8650", HardwareInfo.socName("Qualcomm", " SM8650 "));
        check("Qualcomm SM8650", HardwareInfo.socName("QUALCOMM", "Qualcomm SM8650"));
        check("Tensor G3", HardwareInfo.socName("unknown", "Tensor G3"));
        check("", HardwareInfo.socName("Android", "unknown"));
        String info = "Processor: ARMv8\nprocessor: 0\nHardware\t: Example Chip\nSerial: private";
        check("Example Chip", HardwareInfo.cpuName(new BufferedReader(new StringReader(info))));
        check("", HardwareInfo.cpuName(new BufferedReader(new StringReader("processor: 0\n"))));
        check("integrated", HardwareInfo.rendererKind("Adreno (TM) 750"));
        check("integrated", HardwareInfo.rendererKind("Mali-G78"));
        check("integrated", HardwareInfo.rendererKind("PowerVR Rogue GE8320"));
        check("software", HardwareInfo.rendererKind("lavapipe"));
        check("software", HardwareInfo.rendererKind("ANGLE (Google, SwiftShader)"));
        check(null, HardwareInfo.rendererKind("Unclassified renderer"));

        Path root = Files.createTempDirectory("nagi-ram-");
        root.toFile().deleteOnExit();
        check(Collections.emptySet(), HardwareInfo.memoryParts(root.resolve("unavailable").toFile()));
        part(root, "memory@0", "part-number", " MT62 \0");
        part(root, "memory@A0000000", "part-number", "MT62");
        part(root, "memory@40000000", "part-number", "000000");
        part(root, "memory", "serial-number", "private");
        part(root, "memory-controller", "part-number", "not a DRAM module");
        check(Collections.singleton("MT62"), HardwareInfo.memoryParts(root.toFile()));
        System.out.println("Android SoC, renderer and optional DRAM names OK");
    }
}
