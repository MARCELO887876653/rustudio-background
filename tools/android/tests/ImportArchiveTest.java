package io.github.rippelz.rustudio;
import java.io.*;
import java.nio.file.*;
import java.util.*;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.zip.*;
public class ImportArchiveTest {
    static void check(boolean v,String message){if(!v)throw new AssertionError(message);}
    static byte[] zip(String... names)throws IOException{
        ByteArrayOutputStream b=new ByteArrayOutputStream();
        try(ZipOutputStream z=new ZipOutputStream(b)){for(String n:names){z.putNextEntry(new ZipEntry(n));z.write(new byte[]{1,2,3});z.closeEntry();}}
        return b.toByteArray();
    }
    static byte[] zipLarge(String name,byte[] payload)throws IOException{
        ByteArrayOutputStream b=new ByteArrayOutputStream();
        try(ZipOutputStream z=new ZipOutputStream(b)){z.putNextEntry(new ZipEntry(name));z.write(payload);z.closeEntry();}
        return b.toByteArray();
    }
    static void deleteTree(Path root)throws IOException{
        try(java.util.stream.Stream<Path> paths=Files.walk(root)){
            for(Path p:paths.sorted(Comparator.reverseOrder()).toArray(Path[]::new))Files.deleteIfExists(p);
        }
    }
    public static void main(String[] args)throws Exception{
        Path root=Files.createTempDirectory("import-archive-test");
        ImportArchive a=new ImportArchive(root.toFile());
        byte[] bytes=zip("model.obj","textures/color.png","sounds/test.wav","script.luau","place.rbxl","model.rbxm","textures/material.mtl","notes.txt","../outside.png","/outside.png");
        a.add("pack.zip",()->new ByteArrayInputStream(bytes),bytes.length);
        check(a.entries.size()==10,"one result per ZIP entry");
        check(Files.isRegularFile(root.resolve("archive-1/textures/color.png")),"hierarchy preserved");
        check(Files.isRegularFile(root.resolve("archive-1/script.luau")),"script staged");
        check(Files.isRegularFile(root.resolve("archive-1/place.rbxl")),"place staged");
        check(a.entries.stream().filter(e->e.path!=null).count()==7,"unsupported and unsafe paths rejected");
        check(!Files.exists(root.resolve("outside.png")),"no extraction escape");
        a.add("asset.PNG",()->new ByteArrayInputStream(new byte[]{1}),1);
        check(Files.isRegularFile(root.resolve("selected/asset.PNG")),"direct file");
        a.add("asset.PNG",()->new ByteArrayInputStream(new byte[]{9}),1);
        check(Files.readAllBytes(root.resolve("selected/asset.PNG"))[0]==1,"no overwrite");
        a.add("bad.zip",()->new ByteArrayInputStream(new byte[]{1}),1);
        check(a.entries.get(a.entries.size()-1).path==null,"invalid archive reported");

        // Exercise actual >4 MiB disk streaming for both a selected file and ZIP.
        byte[] large=new byte[8*1024*1024];
        new Random(2026).nextBytes(large);
        AtomicInteger progressCalls=new AtomicInteger();
        ImportArchive big=new ImportArchive(Files.createTempDirectory("import-large-test").toFile());
        big.setSelectionTotal(2);
        big.setProgressListener((name,copied,expected,selection,total)->{
            if(copied>0&&expected>0&&copied<=expected)progressCalls.incrementAndGet();
        });
        big.add("large.obj",()->new ByteArrayInputStream(large),large.length);
        Path direct=big.root.toPath().resolve("selected/large.obj");
        check(Files.size(direct)==large.length,"8 MiB individual file staged");
        check(Arrays.equals(Files.readAllBytes(direct),large),"8 MiB file contents preserved");
        byte[] zipLarge=zipLarge("nested/large.obj",large);
        check(zipLarge.length>4*1024*1024,"test ZIP itself exceeds former 4 MiB limit");
        big.add("large.zip",()->new ByteArrayInputStream(zipLarge),zipLarge.length);
        Path extracted=big.root.toPath().resolve("archive-2/nested/large.obj");
        check(Files.size(extracted)==large.length,"8 MiB ZIP entry extracted");
        check(Arrays.equals(Files.readAllBytes(extracted),large),"8 MiB ZIP contents preserved");
        check(progressCalls.get()>0,"byte-level progress callbacks fired");
        deleteTree(big.root.toPath());
        deleteTree(root);
        System.out.println("PASS 15/15 archive assertions (8 MiB file + >4 MiB ZIP streamed)");
    }
}
