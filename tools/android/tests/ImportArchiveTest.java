package io.github.rippelz.rustudio;
import java.io.*;
import java.nio.file.*;
import java.util.zip.*;
public class ImportArchiveTest {
    static void check(boolean v,String message){if(!v)throw new AssertionError(message);}
    static byte[] zip(String... names)throws IOException{
        ByteArrayOutputStream b=new ByteArrayOutputStream();
        try(ZipOutputStream z=new ZipOutputStream(b)){for(String n:names){z.putNextEntry(new ZipEntry(n));z.write(new byte[]{1,2,3});z.closeEntry();}}
        return b.toByteArray();
    }
    public static void main(String[] args)throws Exception{
        Path root=Files.createTempDirectory("import-archive-test");
        ImportArchive a=new ImportArchive(root.toFile());
        byte[] bytes=zip("model.obj","textures/color.png","sounds/test.wav","script.luau","place.rbxl","model.rbxm","textures/material.mtl","notes.txt","../outside.png","/outside.png");
        a.add("pack.zip",()->new ByteArrayInputStream(bytes));
        check(a.entries.size()==10,"one result per ZIP entry");
        check(Files.isRegularFile(root.resolve("archive-1/textures/color.png")),"hierarchy preserved");
        check(Files.isRegularFile(root.resolve("archive-1/script.luau")),"script staged");
        check(Files.isRegularFile(root.resolve("archive-1/place.rbxl")),"place staged");
        check(a.entries.stream().filter(e->e.path!=null).count()==7,"unsupported and unsafe paths rejected");
        check(!Files.exists(root.resolve("outside.png")),"no extraction escape");
        a.add("asset.PNG",()->new ByteArrayInputStream(new byte[]{1}));
        check(Files.isRegularFile(root.resolve("selected/asset.PNG")),"direct file");
        a.add("asset.PNG",()->new ByteArrayInputStream(new byte[]{9}));
        check(Files.readAllBytes(root.resolve("selected/asset.PNG"))[0]==1,"no overwrite");
        a.add("bad.zip",()->new ByteArrayInputStream(new byte[]{1}));
        check(a.entries.get(a.entries.size()-1).path==null,"invalid archive reported");
        System.out.println("PASS 9/9 archive staging assertions");
    }
}
