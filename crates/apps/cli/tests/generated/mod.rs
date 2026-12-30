//! A building written for the tests that check a model again and again.

/// A box `[length, width, depth]` centred at `(x, y)`, its bottom at `z`,
/// as instances `#first` to `#first + 9`; `PL`, `REP` and `GID` in
/// `product` become its placement, shape and identity.
fn placed_box(
    first: u32,
    [x, y, z]: [f64; 3],
    [length, width, depth]: [f64; 3],
    product: &str,
) -> String {
    let [
        origin,
        frame,
        placement,
        p,
        pos,
        profile,
        solid,
        shape,
        definition,
        object,
    ] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9].map(|offset| first + offset);
    format!(
        "#{origin}=IFCCARTESIANPOINT((0.,0.,{z:.2}));\n\
         #{frame}=IFCAXIS2PLACEMENT3D(#{origin},$,$);\n\
         #{placement}=IFCLOCALPLACEMENT($,#{frame});\n\
         #{p}=IFCCARTESIANPOINT(({x:.2},{y:.2}));\n\
         #{pos}=IFCAXIS2PLACEMENT2D(#{p},$);\n\
         #{profile}=IFCRECTANGLEPROFILEDEF(.AREA.,$,#{pos},{length:.2},{width:.2});\n\
         #{solid}=IFCEXTRUDEDAREASOLID(#{profile},#2,#4,{depth:.2});\n\
         #{shape}=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#{solid}));\n\
         #{definition}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{shape}));\n\
         #{object}={};\n",
        product
            .replace("GID", &format!("{object:022}"))
            .replace("PL", &format!("#{placement}"))
            .replace("REP", &format!("#{definition}")),
    )
}

/// A storey of `rows` rows of three rooms, each 4 x 3 m and 2.5 m high,
/// between walls 0.2 m thick on a slab: every room holds a table, every
/// other one a wardrobe along its north wall, and every third a cabinet
/// in its south-west corner, so the free-floor circle and rectangle rules
/// search each room's floor (a shape fits some rooms and not others). The
/// walls, slab and furniture are contained in the storey, its rooms
/// aggregated into it, so relationship walks reach them.
pub fn building(rows: u32) -> String {
    let space = "IFCSPACE('GID',$,'Room',$,$,PL,REP,$,.ELEMENT.,$,$)";
    let wall = "IFCWALL('GID',$,'Wall',$,$,PL,REP,$,.STANDARD.)";
    let slab = "IFCSLAB('GID',$,'Floor',$,$,PL,REP,$,.FLOOR.)";
    let furniture = "IFCFURNITURE('GID',$,'Furniture',$,$,PL,REP,$,$)";
    let (columns, length, width) = (3_u32, 4.2, 3.2);
    let (span_x, span_y) = (f64::from(columns) * length, f64::from(rows) * width);
    let mut data = placed_box(
        100,
        [span_x / 2.0, span_y / 2.0, -0.2],
        [span_x + 0.2, span_y + 0.2, 0.2],
        slab,
    );
    let mut spaces = Vec::new();
    let mut contained = vec![109];
    let mut next = 200;
    let mut add = |data: &mut String, centre: [f64; 3], size: [f64; 3], product: &str| {
        data.push_str(&placed_box(next, centre, size, product));
        next += 10;
        next - 1
    };
    // Walls along x (south of each row, and north of the last) and along y.
    for row in 0..=rows {
        let y = f64::from(row) * width;
        contained.push(add(
            &mut data,
            [span_x / 2.0, y, 0.0],
            [span_x + 0.2, 0.2, 2.7],
            wall,
        ));
    }
    for column in 0..=columns {
        let x = f64::from(column) * length;
        contained.push(add(
            &mut data,
            [x, span_y / 2.0, 0.0],
            [0.2, span_y - 0.2, 2.7],
            wall,
        ));
    }
    let mut room = 0;
    for row in 0..rows {
        for column in 0..columns {
            room += 1;
            let (x, y) = (f64::from(column) * length, f64::from(row) * width);
            spaces.push(add(
                &mut data,
                [x + length / 2.0, y + width / 2.0, 0.0],
                [length - 0.2, width - 0.2, 2.5],
                space,
            ));
            contained.push(add(
                &mut data,
                [x + 2.6, y + 1.4, 0.0],
                [1.2, 0.8, 0.75],
                furniture,
            ));
            if room % 2 == 0 {
                contained.push(add(
                    &mut data,
                    [x + 2.1, y + width - 0.45, 0.0],
                    [2.0, 0.6, 2.0],
                    furniture,
                ));
            }
            if room % 3 == 0 {
                contained.push(add(
                    &mut data,
                    [x + 0.5, y + 0.5, 0.0],
                    [0.6, 0.6, 0.9],
                    furniture,
                ));
            }
        }
    }
    let list = |ids: &[u32]| {
        ids.iter()
            .map(|id| format!("#{id}"))
            .collect::<Vec<_>>()
            .join(",")
    };
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
         #1=IFCCARTESIANPOINT((0.,0.,0.));\n\
         #2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
         #3=IFCLOCALPLACEMENT($,#2);\n\
         #4=IFCDIRECTION((0.,0.,1.));\n\
         #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#2,$);\n\
         #6=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
         #7=IFCSIUNIT(*,.AREAUNIT.,$,.SQUARE_METRE.);\n\
         #8=IFCUNITASSIGNMENT((#6,#7));\n\
         #9=IFCPROJECT('0000000000000000000009',$,'P',$,$,$,$,(#5),#8);\n\
         #10=IFCBUILDING('0000000000000000000010',$,'B',$,$,#3,$,$,.ELEMENT.,$,$,$);\n\
         #11=IFCBUILDINGSTOREY('0000000000000000000011',$,'0',$,$,#3,$,$,.ELEMENT.,0.);\n\
         #12=IFCRELAGGREGATES('0000000000000000000012',$,$,$,#9,(#10));\n\
         #13=IFCRELAGGREGATES('0000000000000000000013',$,$,$,#10,(#11));\n\
         #14=IFCRELAGGREGATES('0000000000000000000014',$,$,$,#11,({}));\n\
         #15=IFCRELCONTAINEDINSPATIALSTRUCTURE('0000000000000000000015',$,$,$,({}),#11);\n\
         {data}ENDSEC;\nEND-ISO-10303-21;\n",
        list(&spaces),
        list(&contained),
    )
}
