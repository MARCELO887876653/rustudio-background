package io.github.rippelz.rustudio;

import android.app.*;
import android.content.*;
import android.database.Cursor;
import android.net.Uri;
import android.os.*;
import android.os.storage.*;
import android.provider.*;
import android.widget.*;
import java.io.*;
import java.util.*;
import java.util.function.Consumer;
import org.json.*;

/** Local file browser, initiated by a foreground user action. */
final class StorageImport {
    static final int SETTINGS=41004,PICK=41005;
    private final Activity activity;
    private final Consumer<String> finish;
    private final LinkedHashSet<File> selected=new LinkedHashSet<>();
    private File root;
    private boolean done=false;
    StorageImport(Activity a,Consumer<String> f){activity=a;finish=f;}
    private void complete(String path){if(!done){done=true;finish.accept(path);}}
    private boolean allowed(){return Build.VERSION.SDK_INT>=30&&Environment.isExternalStorageManager();}
    void open(){
        if(allowed()){volumes();return;}
        if(Build.VERSION.SDK_INT<30){saf();return;}
        new AlertDialog.Builder(activity).setTitle("Importar arquivos do Android")
            .setMessage("Para navegar pelas pastas do armazenamento compartilhado, autorize Acesso a todos os arquivos. Só serão copiados os arquivos que você selecionar.")
            .setPositiveButton("Configurações",(d,w)->{
                try{
                    Intent i=new Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION,Uri.parse("package:"+activity.getPackageName()));
                    activity.startActivityForResult(i,SETTINGS);
                }catch(Exception e){
                    try{activity.startActivityForResult(new Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION),SETTINGS);}
                    catch(Exception ignored){saf();}
                }
            }).setNeutralButton("Seletor do Android",(d,w)->saf())
            .setNegativeButton("Cancelar",(d,w)->complete(null)).setOnCancelListener(d->complete(null)).show();
    }
    private void saf(){
        try{
            Intent i=new Intent(Intent.ACTION_OPEN_DOCUMENT);i.addCategory(Intent.CATEGORY_OPENABLE);i.setType("*/*");
            i.putExtra(Intent.EXTRA_ALLOW_MULTIPLE,true);i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
            activity.startActivityForResult(i,PICK);
        }catch(Exception e){complete(null);}
    }
    void result(int request,int result,Intent data){
        if(request==SETTINGS){if(allowed())volumes();else saf();return;}
        if(result!=Activity.RESULT_OK||data==null){complete(null);return;}
        ArrayList<Uri> uris=new ArrayList<>();
        ClipData clip=data.getClipData();
        if(clip!=null){for(int j=0;j<clip.getItemCount();j++)uris.add(clip.getItemAt(j).getUri());}
        else if(data.getData()!=null)uris.add(data.getData());
        if(uris.isEmpty()){complete(null);return;}
        if(uris.size()>ImportArchive.MAX_SELECTION){Toast.makeText(activity,"Selecione até 32 arquivos",Toast.LENGTH_LONG).show();saf();return;}
        stage(uris.size(),batch->{for(Uri uri:uris){
            String name="arquivo";long size=-1;
            try(Cursor c=activity.getContentResolver().query(uri,new String[]{OpenableColumns.DISPLAY_NAME,OpenableColumns.SIZE},null,null,null)){
                if(c!=null&&c.moveToFirst()){
                    name=c.getString(0);
                    int sizeColumn=c.getColumnIndex(OpenableColumns.SIZE);
                    if(sizeColumn>=0&&!c.isNull(sizeColumn))size=c.getLong(sizeColumn);
                }
            }catch(Exception ignored){}
            if(name==null)name="arquivo";
            final Uri u=uri;batch.add(name,()->activity.getContentResolver().openInputStream(u),size);
        }});
    }
    private void volumes(){
        if(!allowed()){saf();return;}
        ArrayList<File> roots=new ArrayList<>();
        ArrayList<String> names=new ArrayList<>();
        roots.add(Environment.getExternalStorageDirectory());names.add("Armazenamento interno");
        StorageManager sm=(StorageManager)activity.getSystemService(Context.STORAGE_SERVICE);
        if(sm!=null&&Build.VERSION.SDK_INT>=30){
            for(StorageVolume v:sm.getStorageVolumes()){
                File f=v.getDirectory();
                if(!v.isPrimary()&&f!=null&&f.isDirectory()&&f.canRead()){roots.add(f);names.add(v.getDescription(activity));}
            }
        }
        new AlertDialog.Builder(activity).setTitle("Escolher armazenamento")
            .setItems(names.toArray(new String[0]),(d,w)->{try{root=roots.get(w).getCanonicalFile();browse(root);}catch(IOException e){complete(null);}})
            .setNeutralButton("Seletor do Android",(d,w)->saf()).setNegativeButton("Cancelar",(d,w)->complete(null))
            .setOnCancelListener(d->complete(null)).show();
    }
    private boolean inside(File f){
        try{String p=f.getCanonicalPath(),r=root.getCanonicalPath();return p.equals(r)||p.startsWith(r+File.separator);}
        catch(IOException e){return false;}
    }
    private void browse(File dir){
        if(!allowed()){saf();return;}
        if(!inside(dir)){complete(null);return;}
        File[] list=dir.listFiles(f->inside(f)&&f.canRead()&&(f.isDirectory()||f.isFile()));
        if(list==null){Toast.makeText(activity,"Pasta inacessível",Toast.LENGTH_SHORT).show();if(dir.equals(root))volumes();else browse(dir.getParentFile());return;}
        Arrays.sort(list,Comparator.comparing((File f)->!f.isDirectory()).thenComparing(File::getName,String.CASE_INSENSITIVE_ORDER));
        ArrayList<File> rows=new ArrayList<>(Arrays.asList(list));
        String[] labels=new String[rows.size()+1];labels[0]="↑ Voltar";
        for(int j=0;j<rows.size();j++){File f=rows.get(j);labels[j+1]=(f.isDirectory()?"📁 ":selected.contains(f)?"✓ ":"")+f.getName();}
        AlertDialog dialog=new AlertDialog.Builder(activity).setTitle(dir.getName()+" · "+selected.size()+" selecionado(s)")
            .setItems(labels,(d,w)->{
                if(w==0){if(dir.equals(root))volumes();else browse(dir.getParentFile());return;}
                File f=rows.get(w-1);if(f.isDirectory()){browse(f);return;}
                if(!selected.remove(f)){if(selected.size()<ImportArchive.MAX_SELECTION)selected.add(f);else Toast.makeText(activity,"Limite: 32 arquivos",Toast.LENGTH_SHORT).show();}
                browse(dir);
            }).setPositiveButton("Importar selecionados",(d,w)->{
                if(selected.isEmpty()){browse(dir);return;}
                ArrayList<File> files=new ArrayList<>(selected);
                stage(files.size(),batch->{for(File f:files)batch.add(f.getName(),()->{
                    if(!allowed()||!f.isFile()||!f.canRead())throw new IOException("Acesso revogado ou arquivo indisponível");
                    return new FileInputStream(f);
                },f.length());});
            }).setNeutralButton("Limpar seleção",(d,w)->{selected.clear();browse(dir);})
            .setNegativeButton("Cancelar",(d,w)->complete(null)).setOnCancelListener(d->complete(null)).create();
        dialog.show();
    }
    interface Work {void run(ImportArchive batch);}
    private static String formatBytes(long value){
        if(value<1024)return value+" B";
        if(value<1024L*1024)return String.format(Locale.ROOT,"%.1f KiB",value/1024.0);
        return String.format(Locale.ROOT,"%.1f MiB",value/(1024.0*1024.0));
    }
    private void stage(int total,Work work){
        ProgressDialog progress=new ProgressDialog(activity);
        progress.setTitle("Preparando importação");
        progress.setMessage("Aguarde enquanto os arquivos são copiados em blocos.");
        progress.setProgressStyle(ProgressDialog.STYLE_HORIZONTAL);
        progress.setMax(100);progress.setIndeterminate(true);progress.setCancelable(false);progress.show();
        new Thread(()->{
            try{
                File dir=new File(activity.getFilesDir(),"storage-imports/"+UUID.randomUUID());
                ImportArchive batch=new ImportArchive(dir);
                batch.setSelectionTotal(total);
                batch.setProgressListener((name,copied,expected,selection,selectionCount)->activity.runOnUiThread(()->{
                    if(!progress.isShowing())return;
                    String message="Arquivo "+selection+"/"+selectionCount+"\n"+name+"\n"+formatBytes(copied);
                    if(expected>0)message+=" / "+formatBytes(expected);
                    progress.setMessage(message);
                    if(expected>0){
                        progress.setIndeterminate(false);
                        progress.setProgress((int)Math.min(100,(copied*100L)/expected));
                    }else progress.setIndeterminate(true);
                }));
                work.run(batch);
                JSONArray array=new JSONArray();
                for(ImportArchive.Entry e:batch.entries){
                    JSONObject item=new JSONObject();item.put("name",e.name);item.put("path",e.path==null?JSONObject.NULL:e.path);item.put("status",e.status);array.put(item);
                }
                File manifest=new File(dir,"manifest.json");
                try(Writer out=new OutputStreamWriter(new FileOutputStream(manifest),java.nio.charset.StandardCharsets.UTF_8)){out.write(array.toString());}
                activity.runOnUiThread(()->{if(progress.isShowing())progress.dismiss();complete(manifest.getAbsolutePath());});
            }catch(Exception e){
                activity.runOnUiThread(()->{if(progress.isShowing())progress.dismiss();Toast.makeText(activity,"Falha ao preparar importação: "+e.getMessage(),Toast.LENGTH_LONG).show();complete(null);});
            }
        },"storage-import").start();
    }
}
