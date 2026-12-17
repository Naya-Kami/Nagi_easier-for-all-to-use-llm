package jp.nagi.chat;

import java.io.File;
import java.io.IOException;

// Run on a host JDK with the files from adapters.py and sd_fixture.py.
final class ModelFileCheck {
    static void expect(File f, boolean image, boolean lora, boolean valid) throws IOException {
        try {
            ModelFile.inspect(f, image, lora);
            if (!valid) throw new AssertionError("Unexpectedly accepted " + f);
        } catch (Transfer.Problem e) {
            if (valid) throw new AssertionError(f.getName()+" "+e.getMessage(),e);
        }
    }
    public static void main(String[] args) throws Exception {
        File sd = new File(args[0],"shape.model");
        File sdLora = new File(args[0],"sd-test.safetensors");
        File ggufLora = new File(args[0],"qwen-test.gguf");
        File qwen = new File(args[1]);
        expect(sd,true,false,true);
        expect(sd,true,true,false);
        expect(sdLora,true,true,true);
        expect(sdLora,true,false,false);
        expect(sdLora,false,true,false);
        expect(ggufLora,false,true,true);
        expect(ggufLora,false,false,false);
        expect(ggufLora,true,true,false);
        expect(qwen,false,false,true);
        expect(qwen,false,true,false);
        if (args.length > 2 && !ModelFile.inspect(new File(args[2]),false,false))
            throw new AssertionError("4B identification failed");
        System.out.println("Model / LoRA file identification OK");
    }
}
