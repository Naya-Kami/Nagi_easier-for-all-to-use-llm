package jp.nagi.chat;

import java.io.File;
import java.io.IOException;

// Run on a host JDK with the files from adapters.py and sd_fixture.py.
final class ModelFileCheck {
    static void expect(File f, boolean image, boolean lora, boolean valid) throws IOException {
        String error = ModelFile.validate(f, image, lora);
        if ((error == null) != valid) throw new AssertionError(f.getName()+" "+error);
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
        System.out.println("Model / LoRA file identification OK");
    }
}
