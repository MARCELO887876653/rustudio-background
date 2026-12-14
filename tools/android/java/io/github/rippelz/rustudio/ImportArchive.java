package io.github.rippelz.rustudio;

import java.io.*;
import java.util.*;
import java.util.zip.*;

/** Stages selected files in a fresh app-private directory using bounded streams. */
final class ImportArchive {
    static final int MAX_FILES=256, MAX_SELECTION=32;
    static final long MAX_FILE=64L*1024*1024, MAX_TOTAL=256L*1024*1024, MAX_ZIP=128L*1024*1024;
    static final Set<String> TYPES=new HashSet<>(Arrays.asList("rbxl","rbxlx","rbxm","rbxmx","lua","luau","fbx","obj","gltf","glb","mesh","png","jpg","jpeg","bmp","tga","dds","mp3","ogg","wav","flac","bin","mtl"));
    static final class Entry {
        final String name,path,status;
        Entry(String n,String p,String s){name=n;path=p;status=s;}
    }
    interface Source { InputStream open() throws IOException; }
    interface ProgressListener {
        void update(String name,long copied,long expected,int selection,int selectionTotal);
    }
    final File root;
    final List<Entry> entries=new ArrayList<>();
    private long total;
    private int selections,selectionTotal=1;
    private ProgressListener progress;
    ImportArchive(File root) throws IOException {
        this.root=root.getCanonicalFile();
        if(!this.root.isDirectory()&&!this.root.mkdirs()) throw new IOException("Pasta de importação indisponível");
    }
    void setSelectionTotal(int count){selectionTotal=Math.max(1,count);}
    void setProgressListener(ProgressListener listener){progress=listener;}
    private void report(String name,long copied,long expected){
        if(progress!=null)progress.update(name,copied,expected,selections,selectionTotal);
    }
    static String ext(String name){int i=name.lastIndexOf('.');return i<0?"":name.substring(i+1).toLowerCase(Locale.ROOT);}
    static String safeRelative(String name) throws IOException {
        if(name.isEmpty()||name.length()>512||name.indexOf('\\')>=0||name.indexOf(':')>=0||name.startsWith("/")||name.chars().anyMatch(Character::isISOControl)) throw new IOException("Caminho inválido");
        for(String part:name.split("/",-1)) if(part.isEmpty()||part.equals(".")||part.equals("..")) throw new IOException("Caminho inválido");
        return name;
    }
    private File destination(String relative) throws IOException {
        File f=new File(root,safeRelative(relative)).getCanonicalFile();
        if(!f.getPath().startsWith(root.getPath()+File.separator)) throw new IOException("Caminho fora da importação");
        return f;
    }
    void failure(String name,String reason){if(entries.size()<MAX_FILES) entries.add(new Entry(name,null,reason));}
    private void copy(InputStream in,File out,long limit,boolean countTotal,String label,long expected,String tooLarge) throws IOException {
        if(out.exists()) throw new IOException("Nome duplicado");
        if(!out.getParentFile().isDirectory()&&!out.getParentFile().mkdirs()) throw new IOException("Pasta indisponível");
        long n=0,lastReport=0;boolean ok=false;
        report(label,0,expected);
        try(OutputStream stream=new BufferedOutputStream(new FileOutputStream(out))){
            byte[] buf=new byte[32768];int k;
            while((k=in.read(buf))!=-1){
                n+=k;
                if(n>limit)throw new IOException(tooLarge);
                if(countTotal&&total+n>MAX_TOTAL)throw new IOException("A importação ultrapassa o limite total de 256 MiB.");
                stream.write(buf,0,k);
                if(n-lastReport>=256L*1024){report(label,n,expected);lastReport=n;}
            }
            ok=true;
        }finally{if(!ok)out.delete();}
        if(countTotal)total+=n;
        report(label,n,expected>0?expected:n);
    }
    private void stage(String name,String relative,Source source,long expected){
        if(entries.size()>=MAX_FILES)return;
        if(!TYPES.contains(ext(relative))){failure(name,"Formato não suportado");return;}
        try{
            File out=destination(relative);
            try(InputStream in=source.open()){
                if(in==null)throw new IOException("Arquivo indisponível");
                copy(in,out,MAX_FILE,true,name,expected,"O arquivo excede o limite de 64 MiB por arquivo.");
            }
            entries.add(new Entry(name,relative,"Preparado"));
        }catch(Exception e){failure(name,"Falha: "+e.getMessage());}
    }
    void add(String rawName,Source source){add(rawName,source,-1);}
    void add(String rawName,Source source,long expected){
        if(entries.size()>=MAX_FILES)return;
        if(++selections>MAX_SELECTION){failure(rawName,"Limite de seleção: 32 arquivos por lote.");return;}
        report(rawName,0,expected);
        try{
            String name=safeRelative(rawName);
            if(name.indexOf('/')>=0)throw new IOException("Nome inválido");
            if(!"zip".equals(ext(name))){stage(name,"selected/"+name,source,expected);return;}
            File tmp=destination("archive-"+selections+".zip");
            try{
                try(InputStream in=source.open()){
                    if(in==null)throw new IOException("Arquivo indisponível");
                    copy(in,tmp,MAX_ZIP,false,name,expected,"O arquivo ZIP excede o limite de 128 MiB.");
                }
                try(ZipFile zip=new ZipFile(tmp)){
                    if(zip.size()>MAX_FILES-entries.size()-1)throw new IOException("ZIP excede o limite de 256 entradas");
                    int before=entries.size();Set<String> seen=new HashSet<>();
                    Enumeration<? extends ZipEntry> all=zip.entries();
                    while(all.hasMoreElements()){
                        ZipEntry e=all.nextElement();if(e.isDirectory())continue;
                        String label=name+" / "+e.getName();
                        try{
                            String rel=safeRelative(e.getName());
                            if(!seen.add(rel.toLowerCase(Locale.ROOT)))throw new IOException("Entrada duplicada");
                            if(e.getSize()>MAX_FILE)throw new IOException("Arquivo dentro do ZIP excede o limite de 64 MiB.");
                            stage(label,"archive-"+selections+"/"+rel,()->zip.getInputStream(e),e.getSize());
                        }catch(Exception err){failure(label,"Ignorado: "+err.getMessage());}
                    }
                    if(entries.size()==before)failure(name,"ZIP sem arquivos compatíveis");
                }
            }finally{tmp.delete();}
        }catch(Exception e){failure(rawName,"Falha: "+e.getMessage());}
    }
}
