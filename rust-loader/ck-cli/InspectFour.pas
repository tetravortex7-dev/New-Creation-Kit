unit InspectLists;
var lines: TStringList;

procedure Inspect(f: IInterface; edid: string);
var rec, group, link, item: IInterface;
    i, j: integer;
    s: string;
begin
    rec := MainRecordByEditorID(GroupBySignature(f, 'FLST'), edid);
    if not Assigned(rec) then begin
        lines.Add('MISSING ' + edid);
        Exit;
    end;
    lines.Add('LIST ' + edid + ' ' + IntToHex(GetLoadOrderFormID(rec),8));
    for i := 0 to ElementCount(rec) - 1 do begin
        group := ElementByIndex(rec,i);
        lines.Add('GROUP ' + Name(group) + ' ' + IntToStr(ElementCount(group)));
        for j := 0 to ElementCount(group)-1 do begin
            item := ElementByIndex(group,j);
            if Signature(item) = 'LNAM' then begin
                link := LinksTo(item);
                s := 'REF ' + edid + ' ' + IntToStr(j) + ' ' + IntToHex(GetNativeValue(item),8);
                if Assigned(link) then
                    s := s + ' -> ' + IntToHex(GetLoadOrderFormID(link),8) + ' ' + Signature(link) + ' ' + GetFileName(GetFile(link)) + ' ' + EditorID(link)
                else s := s + ' -> NONE';
                lines.Add(s);
            end;
        end;
    end;
end;

function Initialize: integer;
var i: integer; f: IInterface;
begin
    lines := TStringList.Create;
    for i := 0 to FileCount-1 do begin
        f := FileByIndex(i);
        lines.Add('FILE ' + GetFileName(f));
        if SameText(GetFileName(f),'Fallout4.esm') then Inspect(f,'HC_Rules');
        if SameText(GetFileName(f),'SimSettlements.esm') then Inspect(f,'kgSIM_AVTester');
    end;
    lines.SaveToFile(ProgramPath + 'links-four.txt');
    lines.Free;
    Result := 0;
end;
end.
